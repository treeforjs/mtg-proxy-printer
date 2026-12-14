//! The textured foil's grooves for the sheet on show, worked out on a thread of their own and
//! drawn over the cards in the Cut step as one picture.

use std::sync::mpsc::{Receiver, channel};

use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::doc::Doc;
use crate::cutpaths::Path;

/// Pixels per millimetre of the picture of the grooves.
const SCALE: f32 = 6.0;

/// What a picture was drawn for: the project, the sheet, and the project's revision.
type Key = (u64, usize, u64);

struct Done {
    key: Key,
    image: Option<egui::ColorImage>,
    length_mm: f64,
    grooves: usize,
}

/// The grooves of a sheet, ready to draw.
pub struct Preview {
    pub texture: Option<egui::TextureHandle>,
    pub length_mm: f64,
    pub grooves: usize,
}

#[derive(Default)]
pub struct Grooves {
    shown: Option<(Key, Preview)>,
    /// The last picture asked for, so one that can't be drawn isn't asked for again.
    asked: Option<Key>,
    rx: Option<Receiver<Done>>,
}

impl Grooves {
    /// The grooves of the doc's sheet, if its project is textured: the last ones worked out for
    /// that sheet while newer ones are on their way.
    pub fn get(&mut self, ctx: &egui::Context, doc: &Doc) -> Option<&Preview> {
        self.poll(ctx);
        let texture = doc.project.texture.as_ref()?;
        let key = (doc.id, doc.sheet, doc.revision);
        if self.rx.is_none() && self.asked != Some(key) {
            self.asked = Some(key);
            if let Ok(layout) = &doc.layout {
                let (project, layout, texture, sheet, ctx) = (doc.project.clone(), layout.clone(), texture.clone(), doc.sheet, ctx.clone());
                let (tx, rx) = channel();
                let spawned = std::thread::Builder::new().name("grooves".into()).spawn(move || {
                    let paths = crate::texture::sheet_grooves(&project, &layout, sheet, &texture, 1);
                    let (length_mm, grooves) = crate::texture::measure(&paths);
                    let image = draw(&paths, layout.width, layout.height);
                    let _ = tx.send(Done { key, image, length_mm, grooves });
                    ctx.request_repaint();
                });
                if spawned.is_ok() {
                    self.rx = Some(rx);
                }
            }
        }
        self.peek(doc)
    }

    /// The grooves last worked out for the doc's sheet, without asking for newer ones.
    pub fn peek(&self, doc: &Doc) -> Option<&Preview> {
        self.shown.as_ref().filter(|(k, _)| k.0 == doc.id && k.1 == doc.sheet).map(|(_, p)| p)
    }

    /// Whether newer grooves are being worked out.
    pub fn working(&self) -> bool {
        self.rx.is_some()
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(done) => {
                self.rx = None;
                let texture = done.image.map(|img| ctx.load_texture("grooves", img, egui::TextureOptions::LINEAR));
                self.shown = Some((done.key, Preview { texture, length_mm: done.length_mm, grooves: done.grooves }));
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.rx = None,
        }
    }
}

/// The grooves on a transparent page `w` × `h` millimetres: a dark line with a bright one down
/// its middle, so they show on light and dark art alike.
fn draw(paths: &[Path], w: f64, h: f64) -> Option<egui::ColorImage> {
    let mut pix = Pixmap::new((w as f32 * SCALE).ceil() as u32, (h as f32 * SCALE).ceil() as u32)?;
    let mut pb = PathBuilder::new();
    for p in paths {
        let mut points = p.iter();
        let Some(&(x, y)) = points.next() else { continue };
        pb.move_to(x as f32, y as f32);
        for &(x, y) in points {
            pb.line_to(x as f32, y as f32);
        }
    }
    let Some(path) = pb.finish() else {
        return Some(egui::ColorImage::from_rgba_premultiplied([pix.width() as usize, pix.height() as usize], pix.data()));
    };
    let scale = Transform::from_scale(SCALE, SCALE);
    for (width, [r, g, b, a]) in [(0.45, [30, 22, 8, 170]), (0.18, [255, 240, 190, 255])] {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, a);
        paint.anti_alias = true;
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        pix.stroke_path(&path, &paint, &stroke, scale, None);
    }
    Some(egui::ColorImage::from_rgba_premultiplied([pix.width() as usize, pix.height() as usize], pix.data()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grooves_are_drawn_where_they_are_on_the_page() {
        let img = draw(&[vec![(10.0, 10.0), (20.0, 10.0)]], 30.0, 20.0).unwrap();
        assert_eq!(img.size, [180, 120]);
        let at = |x: usize, y: usize| img.pixels[y * 180 + x];
        assert!(at(90, 60).a() > 200, "on the groove");
        assert_eq!(at(90, 100).a(), 0, "clear off it");
        assert!(draw(&[], 30.0, 20.0).is_some());
    }
}
