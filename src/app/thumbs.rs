//! Card thumbnails, decoded on worker threads and uploaded as textures. Search previews are
//! downloaded into the cache first, on the same workers.

use std::collections::HashMap;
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
/// Card thumbnails kept as textures, about 0.9 MB each. Those drawn least recently go first
/// and load again when they're next drawn. A screenful of rows is at most about 80 (a 4K
/// screen stood on end) and a sheet a dozen cards, so this keeps the last few screens
/// scrolled through, and ones on screen are never let go however many there are.
const MAX_THUMBS: usize = 240;
/// Previews kept as textures, likewise; they reload from the disk cache.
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

struct Entry {
    thumb: Thumb,
    /// The frame it was last drawn in.
    drawn: u64,
    /// A search preview rather than a card's own image: kept to a number of their own.
    preview: bool,
}

pub struct Thumbs {
    map: HashMap<PathBuf, Entry>,
    /// Counts frames, from [`Thumbs::poll`].
    frame: u64,
    /// Images' sizes in pixels, read from their headers, for the low-resolution warning.
    sizes: HashMap<PathBuf, Option<(u32, u32)>>,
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
        Self { map: HashMap::new(), frame: 0, sizes: HashMap::new(), tx: ok.then_some(req_tx), rx: done_rx }
    }

    /// Turn finished decodes into textures, and let go of those not drawn for a while. Call
    /// once per frame, before drawing.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        while let Ok((path, result)) = self.rx.try_recv() {
            let thumb = match result {
                Ok(img) => {
                    let size = [img.size[0] as u32, img.size[1] as u32];
                    let texture = ctx.load_texture(format!("thumb:{}", path.display()), img, egui::TextureOptions::LINEAR);
                    Thumb::Ready { texture, size }
                }
                Err(_) => Thumb::Failed,
            };
            // Only if still wanted: forgotten or let go while loading means drop it.
            if let Some(e) = self.map.get_mut(&path)
                && matches!(e.thumb, Thumb::Loading)
            {
                e.thumb = thumb;
            }
        }
        self.let_go(false, MAX_THUMBS);
        self.let_go(true, MAX_PREVIEWS);
    }

    /// Keep at most `max` thumbnails of a kind, letting go of those drawn least recently but
    /// never of one drawn in the last frame: it's on screen.
    fn let_go(&mut self, preview: bool, max: usize) {
        let kept = self.map.values().filter(|e| e.preview == preview).count();
        if kept <= max {
            return;
        }
        let mut old: Vec<(u64, &PathBuf)> =
            self.map.iter().filter(|(_, e)| e.preview == preview && e.drawn + 1 < self.frame).map(|(p, e)| (e.drawn, p)).collect();
        old.sort_unstable();
        let gone: Vec<PathBuf> = old.into_iter().take(kept - max).map(|(_, p)| p.clone()).collect();
        for path in gone {
            self.map.remove(&path);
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
            let thumb = match &self.tx {
                Some(tx) if tx.send(req).is_ok() => Thumb::Loading,
                _ => Thumb::Failed,
            };
            self.map.insert(path.to_path_buf(), Entry { thumb, drawn: self.frame, preview: url.is_some() });
        }
        match self.map.get_mut(path) {
            Some(e) => {
                e.drawn = self.frame;
                &e.thumb
            }
            None => &Thumb::Failed,
        }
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
        self.map.values().filter(|e| matches!(e.thumb, Thumb::Loading)).count()
    }

    /// How many thumbnails are kept as textures.
    #[cfg(test)]
    pub fn textures(&self) -> usize {
        self.map.values().filter(|e| matches!(e.thumb, Thumb::Ready { .. })).count()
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
    use std::time::{Duration, Instant};

    /// `n` small images in a folder of their own, quick to load.
    fn small_images(name: &str, n: usize) -> (PathBuf, Vec<PathBuf>) {
        let dir = std::env::temp_dir().join(format!("mtgpp-thumbs-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = (0..n)
            .map(|i| {
                let path = dir.join(format!("{i}.png"));
                image::RgbaImage::from_pixel(4, 6, image::Rgba([(i % 256) as u8, (i / 256) as u8, 90, 255])).save(&path).unwrap();
                path
            })
            .collect();
        (dir, paths)
    }

    /// Frames, each drawing the thumbnails of `shown`, until none of them is loading.
    fn draw_until_loaded(thumbs: &mut Thumbs, ctx: &egui::Context, shown: &[PathBuf]) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            thumbs.poll(ctx);
            let loading = shown.iter().filter(|p| matches!(thumbs.get(p), Thumb::Loading)).count();
            if loading == 0 {
                return;
            }
            assert!(Instant::now() < deadline, "{loading} still loading");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The texture a thumbnail is kept as, without counting as drawing it.
    fn texture(thumbs: &Thumbs, path: &Path) -> Option<egui::TextureId> {
        match thumbs.map.get(path).map(|e| &e.thumb) {
            Some(Thumb::Ready { texture, .. }) => Some(texture.id()),
            _ => None,
        }
    }

    /// Thumbnail textures egui still holds.
    fn live_textures(ctx: &egui::Context) -> usize {
        ctx.tex_manager().read().allocated().filter(|(_, m)| m.name.starts_with("thumb:")).count()
    }

    #[test]
    fn thumbnails_scrolled_past_are_let_go_and_load_again() {
        let (dir, paths) = small_images("scrolled", MAX_THUMBS + 100);
        let ctx = egui::Context::default();
        let mut thumbs = Thumbs::new(&ctx);
        // Scrolled through 20 rows at a time, each screenful loaded before the next.
        let screens: Vec<&[PathBuf]> = paths.chunks(20).collect();
        for screen in &screens {
            draw_until_loaded(&mut thumbs, &ctx, screen);
            assert!(thumbs.textures() <= MAX_THUMBS, "{} kept", thumbs.textures());
            assert_eq!(live_textures(&ctx), thumbs.textures(), "those let go are freed");
        }
        thumbs.poll(&ctx);
        assert_eq!(thumbs.textures(), MAX_THUMBS);
        // The ones drawn last are kept, the same textures as before; the first ones are gone.
        let kept = &paths[paths.len() - MAX_THUMBS..];
        let ids: Vec<_> = kept.iter().map(|p| texture(&thumbs, p)).collect();
        assert!(ids.iter().all(Option::is_some));
        assert!(paths[..paths.len() - MAX_THUMBS].iter().all(|p| texture(&thumbs, p).is_none()));
        // Scrolled back a little: there at once, nothing loads again.
        let back = &paths[paths.len() - 60..paths.len() - 40];
        thumbs.poll(&ctx);
        assert!(back.iter().all(|p| matches!(thumbs.get(p), Thumb::Ready { .. })));
        assert_eq!(kept.iter().map(|p| texture(&thumbs, p)).collect::<Vec<_>>(), ids);
        // Scrolled back to the top: those load again, and the cap still holds.
        let top = screens[0];
        thumbs.poll(&ctx);
        assert!(top.iter().all(|p| matches!(thumbs.get(p), Thumb::Loading)));
        draw_until_loaded(&mut thumbs, &ctx, top);
        assert!(top.iter().all(|p| texture(&thumbs, p).is_some()));
        thumbs.poll(&ctx);
        assert_eq!(thumbs.textures(), MAX_THUMBS);
        assert!(back.iter().all(|p| texture(&thumbs, p).is_some()), "drawn more recently than the ones let go");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn thumbnails_on_screen_are_kept_however_many() {
        let (dir, paths) = small_images("on-screen", MAX_THUMBS + 30);
        let ctx = egui::Context::default();
        let mut thumbs = Thumbs::new(&ctx);
        // More rows on screen than the cap, as with very small text on a tall screen.
        draw_until_loaded(&mut thumbs, &ctx, &paths);
        let ids: Vec<_> = paths.iter().map(|p| texture(&thumbs, p)).collect();
        assert!(ids.iter().all(Option::is_some));
        for _ in 0..5 {
            thumbs.poll(&ctx);
            for p in &paths {
                thumbs.get(p);
            }
        }
        assert_eq!(paths.iter().map(|p| texture(&thumbs, p)).collect::<Vec<_>>(), ids, "none let go, none loaded again");
        // Once fewer are on screen, the rest go.
        thumbs.poll(&ctx);
        for p in &paths[30..] {
            thumbs.get(p);
        }
        thumbs.poll(&ctx);
        assert_eq!(thumbs.textures(), MAX_THUMBS);
        assert!(paths[..30].iter().all(|p| texture(&thumbs, p).is_none()));
        assert!(paths[30..].iter().all(|p| texture(&thumbs, p).is_some()));
        assert_eq!(live_textures(&ctx), MAX_THUMBS);
        let _ = std::fs::remove_dir_all(dir);
    }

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
