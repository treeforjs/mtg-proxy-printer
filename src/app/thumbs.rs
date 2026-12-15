//! Card thumbnails, decoded on worker threads and uploaded as textures. Search previews are
//! downloaded into the cache first, on the same workers.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Tall enough to stay sharp on a large high-DPI canvas.
const THUMB_HEIGHT: u32 = 560;
/// Decoding threads: a core is left for drawing, and scrolling a long list of cards keeps up
/// with up to four.
fn workers() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1)).clamp(2, 4)
}
/// Search previews show smaller; decoding them smaller keeps long searches light.
const PREVIEW_HEIGHT: u32 = 420;
/// Previews kept as textures; older ones reload from the disk cache when scrolled back to.
const MAX_PREVIEWS: usize = 240;

pub enum Thumb {
    Loading,
    Ready { texture: egui::TextureHandle, size: [u32; 2] },
    Failed,
}

type Decoded = (PathBuf, Result<egui::ColorImage, String>);

/// A file to decode, downloading it from `url` first if it isn't there yet.
struct Request {
    path: PathBuf,
    url: Option<String>,
}

fn load(req: &Request, http: &mut Option<crate::scryfall::UreqHttp>) -> Result<egui::ColorImage, String> {
    if let Some(url) = &req.url
        && !req.path.is_file()
    {
        let http = http.get_or_insert_with(crate::scryfall::UreqHttp::new);
        crate::scryfall::download_to(http, url, &req.path).map_err(|e| e.to_string())?;
    }
    let height = if req.url.is_some() { PREVIEW_HEIGHT } else { THUMB_HEIGHT };
    let t = crate::images::thumbnail(&req.path, height).map_err(|e| e.to_string())?;
    Ok(egui::ColorImage::from_rgba_unmultiplied([t.width() as usize, t.height() as usize], t.as_raw()))
}

pub struct Thumbs {
    map: HashMap<PathBuf, Thumb>,
    /// Images' sizes in pixels, read from their headers, for the low-resolution warning.
    sizes: HashMap<PathBuf, Option<(u32, u32)>>,
    previews: VecDeque<PathBuf>,
    tx: Option<Sender<Request>>,
    rx: Receiver<Decoded>,
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (req_tx, req_rx) = channel::<Request>();
        let (done_tx, done_rx) = channel::<Decoded>();
        let req_rx = Arc::new(Mutex::new(req_rx));
        let mut ok = false;
        for i in 0..workers() {
            let (rx, tx, ctx) = (req_rx.clone(), done_tx.clone(), ctx.clone());
            ok |= std::thread::Builder::new()
                .name(format!("thumbs-{i}"))
                .spawn(move || {
                    let mut http = None;
                    loop {
                        let next = rx.lock().ok().and_then(|r| r.recv().ok());
                        let Some(req) = next else { break };
                        let img = load(&req, &mut http);
                        if tx.send((req.path, img)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                })
                .is_ok();
        }
        Self { map: HashMap::new(), sizes: HashMap::new(), previews: VecDeque::new(), tx: ok.then_some(req_tx), rx: done_rx }
    }

    /// Turn finished decodes into textures. Call once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((path, result)) = self.rx.try_recv() {
            let thumb = match result {
                Ok(img) => {
                    let size = [img.size[0] as u32, img.size[1] as u32];
                    let texture = ctx.load_texture(format!("thumb:{}", path.display()), img, egui::TextureOptions::LINEAR);
                    Thumb::Ready { texture, size }
                }
                Err(_) => Thumb::Failed,
            };
            // Only if still wanted: forgotten or evicted while loading means drop it.
            if let Some(slot) = self.map.get_mut(&path) {
                *slot = thumb;
            }
        }
    }

    /// The thumbnail for `path`, starting to load it if needed.
    pub fn get(&mut self, path: &Path) -> &Thumb {
        self.request(path, None)
    }

    /// The thumbnail of an image on the web, kept at `path` once downloaded.
    pub fn get_remote(&mut self, url: &str, path: &Path) -> &Thumb {
        self.request(path, Some(url))
    }

    fn request(&mut self, path: &Path, url: Option<&str>) -> &Thumb {
        if !self.map.contains_key(path) {
            let req = Request { path: path.to_path_buf(), url: url.map(str::to_owned) };
            let state = match &self.tx {
                Some(tx) if tx.send(req).is_ok() => Thumb::Loading,
                _ => Thumb::Failed,
            };
            self.map.insert(path.to_path_buf(), state);
            if url.is_some() {
                self.previews.push_back(path.to_path_buf());
                while self.previews.len() > MAX_PREVIEWS {
                    if let Some(old) = self.previews.pop_front() {
                        self.map.remove(&old);
                    }
                }
            }
        }
        self.map.get(path).unwrap_or(&Thumb::Failed)
    }

    /// An image's size in pixels, read from its header the first time.
    pub fn pixel_size(&mut self, path: &Path) -> Option<(u32, u32)> {
        // Asked for every card on every frame: no copy of the path once it's known.
        if let Some(size) = self.sizes.get(path) {
            return *size;
        }
        *self.sizes.entry(path.to_path_buf()).or_insert_with(|| crate::images::pixel_size(path))
    }

    /// How many thumbnails are still loading.
    #[cfg(test)]
    pub fn loading(&self) -> usize {
        self.map.values().filter(|t| matches!(t, Thumb::Loading)).count()
    }

    /// Forget a thumbnail so it reloads (after the file changed).
    pub fn forget(&mut self, path: &Path) {
        self.map.remove(path);
        self.sizes.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_thumbnails_load_at_once_and_sizes_are_read_once() {
        let dir = std::env::temp_dir().join(format!("mtgpp-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Taller than a thumbnail, so each is made smaller, and one too short to be.
        let paths: Vec<PathBuf> = (0..12u8)
            .map(|i| {
                let path = dir.join(format!("{i}.png"));
                let h = if i == 0 { 100 } else { 700 };
                image::RgbaImage::from_pixel(500, h, image::Rgba([i * 20, 40, 90, 255])).save(&path).unwrap();
                path
            })
            .collect();
        let ctx = egui::Context::default();
        let mut thumbs = Thumbs::new(&ctx);
        assert!(workers() >= 2 && workers() <= 4);
        for p in &paths {
            assert!(matches!(thumbs.get(p), Thumb::Loading));
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while thumbs.loading() > 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            thumbs.poll(&ctx);
        }
        for (i, p) in paths.iter().enumerate() {
            let Thumb::Ready { size, .. } = thumbs.get(p) else { panic!("{} loaded", p.display()) };
            assert_eq!(*size, if i == 0 { [500, 100] } else { [400, THUMB_HEIGHT] });
        }
        // An image's size is read from its file once, and again only once forgotten.
        assert_eq!(thumbs.pixel_size(&paths[1]), Some((500, 700)));
        image::RgbaImage::from_pixel(50, 70, image::Rgba([0, 0, 0, 255])).save(&paths[1]).unwrap();
        assert_eq!(thumbs.pixel_size(&paths[1]), Some((500, 700)));
        thumbs.forget(&paths[1]);
        assert_eq!(thumbs.pixel_size(&paths[1]), Some((50, 70)));
        assert_eq!(thumbs.pixel_size(&dir.join("none.png")), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
