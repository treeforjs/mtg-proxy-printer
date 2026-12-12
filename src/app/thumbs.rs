//! Card thumbnails, decoded on worker threads and uploaded as textures.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Tall enough to stay sharp on a large high-DPI canvas.
const THUMB_HEIGHT: u32 = 560;
const WORKERS: usize = 2;

pub enum Thumb {
    Loading,
    Ready { texture: egui::TextureHandle, size: [u32; 2] },
    Failed,
}

type Decoded = (PathBuf, Result<egui::ColorImage, String>);

pub struct Thumbs {
    map: HashMap<PathBuf, Thumb>,
    tx: Option<Sender<PathBuf>>,
    rx: Receiver<Decoded>,
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (req_tx, req_rx) = channel::<PathBuf>();
        let (done_tx, done_rx) = channel::<Decoded>();
        let req_rx = Arc::new(Mutex::new(req_rx));
        let mut ok = false;
        for i in 0..WORKERS {
            let (rx, tx, ctx) = (req_rx.clone(), done_tx.clone(), ctx.clone());
            ok |= std::thread::Builder::new()
                .name(format!("thumbs-{i}"))
                .spawn(move || {
                    loop {
                        let next = rx.lock().ok().and_then(|r| r.recv().ok());
                        let Some(path) = next else { break };
                        let img = crate::images::thumbnail(&path, THUMB_HEIGHT)
                            .map_err(|e| e.to_string())
                            .map(|t| egui::ColorImage::from_rgba_unmultiplied([t.width() as usize, t.height() as usize], t.as_raw()));
                        if tx.send((path, img)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                })
                .is_ok();
        }
        Self { map: HashMap::new(), tx: ok.then_some(req_tx), rx: done_rx }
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
            self.map.insert(path, thumb);
        }
    }

    /// The thumbnail for `path`, starting to load it if needed.
    pub fn get(&mut self, path: &Path) -> &Thumb {
        if !self.map.contains_key(path) {
            let state = match &self.tx {
                Some(tx) if tx.send(path.to_path_buf()).is_ok() => Thumb::Loading,
                _ => Thumb::Failed,
            };
            self.map.insert(path.to_path_buf(), state);
        }
        self.map.get(path).unwrap_or(&Thumb::Failed)
    }

    /// Forget a thumbnail so it reloads (after the file changed).
    pub fn forget(&mut self, path: &Path) {
        self.map.remove(path);
    }
}
