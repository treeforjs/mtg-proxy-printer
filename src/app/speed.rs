//! How long the app takes with a big cube, a big collection and a busy design: opening and
//! saving them, drawing each view, laying out sheets, making the PDF and the cuts, and the
//! undo history. Nothing comes from the network: the card images are made up, at the size of
//! Scryfall's PNGs. Run it in release, with the image cache somewhere of its own, so it
//! leaves yours alone, and the settings too, so it times the app as it starts out (it reads
//! settings, but never saves them):
//!
//! ```sh
//! B=/tmp/magiccraft-speed; mkdir -p $B/config
//! XDG_CONFIG_HOME=$B/config XDG_CACHE_HOME=$B/cache MTGPP_SPEED_DIR=$B/files \
//!   cargo test --release --lib speed -- --ignored --nocapture
//! ```
//!
//! The card images are made once and kept in `MTGPP_SPEED_DIR`; the prepared print images go
//! in a folder of the check's own, as they do for every test, and are cleared first, so the
//! PDF times include preparing them.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Vec2, pos2, vec2};

use super::App;
use super::commands::Mode;
use crate::design::text::Text;
use crate::design::{Design, Kind, Shape};
use crate::project::{CardEntry, Project, SheetsOptions};

/// Scryfall's PNG card images.
const CARD_PX: (u32, u32) = (745, 1040);
const WINDOW: Vec2 = vec2(1400.0, 1000.0);

/// The middle of a list of times, and the longest.
fn summary(times: &mut [Duration]) -> (f64, f64) {
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    (times.get(times.len() / 2).copied().map_or(0.0, ms), times.last().copied().map_or(0.0, ms))
}

fn report(what: &str, times: &mut [Duration]) {
    let (mid, worst) = summary(times);
    if times.len() > 1 {
        println!("{what:<58} {mid:>10.2} ms   (worst {worst:.2} ms, {} runs)", times.len());
    } else {
        println!("{what:<58} {mid:>10.2} ms");
    }
}

/// Run `f` `runs` times and report how long it took.
fn time<T>(what: &str, runs: usize, mut f: impl FnMut() -> T) -> T {
    let mut times = Vec::new();
    let mut last = None;
    for _ in 0..runs.max(1) {
        let start = Instant::now();
        last = Some(f());
        times.push(start.elapsed());
    }
    report(what, &mut times);
    last.unwrap_or_else(f)
}

/// A card image like Scryfall's: a dark border with rounded, see-through corners, a frame,
/// art and a text box, each card's colours and grain its own.
fn card_image(seed: u32) -> image::RgbaImage {
    let (w, h) = CARD_PX;
    let r = 36.0f64;
    let hash = |x: u32, y: u32| {
        let mut v = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
        v ^= v >> 15;
        v = v.wrapping_mul(0x2C1B_3C6D);
        v ^ (v >> 12)
    };
    let tint = [(seed * 37 % 200 + 30) as u8, (seed * 91 % 200 + 30) as u8, (seed * 53 % 200 + 30) as u8];
    image::RgbaImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        let (cx, cy) = (fx.clamp(r, f64::from(w) - r), fy.clamp(r, f64::from(h) - r));
        let d = (fx - cx).hypot(fy - cy);
        if d > r + 0.5 {
            return image::Rgba([0, 0, 0, 0]);
        }
        let alpha = if d > r - 0.5 { ((r + 0.5 - d) * 255.0) as u8 } else { 255 };
        let noise = (hash(x, y) % 24) as u8;
        let px = if x < 30 || y < 30 || x >= w - 30 || y >= h - 30 {
            [16 + noise / 4, 16 + noise / 4, 18 + noise / 4]
        } else if (110..590).contains(&y) && (55..690).contains(&x) {
            // The art: smooth colour with grain, like a painting scanned.
            let g = (x / 3 + y / 5) as u8;
            [tint[0].wrapping_add(g / 2).wrapping_add(noise), tint[1].wrapping_add(noise), tint[2].wrapping_sub(g / 3).wrapping_add(noise)]
        } else if y >= 650 && (55..690).contains(&x) {
            let line = (y - 650) % 34 < 14 && x % 9 < 6 && hash(x / 9, (y - 650) / 34) % 5 != 0;
            if line { [30, 28, 26] } else { [236 - noise / 3, 228 - noise / 3, 210 - noise / 3] }
        } else {
            [tint[0] / 2 + 90 + noise / 2, tint[1] / 2 + 90 + noise / 2, tint[2] / 2 + 80 + noise / 2]
        };
        image::Rgba([px[0], px[1], px[2], alpha])
    })
}

/// The card images, made the first time and kept.
fn card_images(dir: &Path, n: usize) -> Vec<PathBuf> {
    let dir = dir.join("cards");
    std::fs::create_dir_all(&dir).unwrap();
    let paths: Vec<PathBuf> = (0..n).map(|i| dir.join(format!("card-{i:04}.png"))).collect();
    let missing: Vec<(usize, &PathBuf)> = paths.iter().enumerate().filter(|(_, p)| !p.is_file()).collect();
    if !missing.is_empty() {
        let start = Instant::now();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        std::thread::scope(|s| {
            for chunk in missing.chunks(missing.len().div_ceil(threads)) {
                s.spawn(move || {
                    for (i, path) in chunk {
                        let tmp = path.with_extension("tmp");
                        let file = std::io::BufWriter::new(std::fs::File::create(&tmp).unwrap());
                        let enc = image::codecs::png::PngEncoder::new_with_quality(
                            file,
                            image::codecs::png::CompressionType::Default,
                            image::codecs::png::FilterType::Adaptive,
                        );
                        card_image(*i as u32).write_with_encoder(enc).unwrap();
                        std::fs::rename(&tmp, path).unwrap();
                    }
                });
            }
        });
        println!("(made {} card images in {:.1} s)", missing.len(), start.elapsed().as_secs_f64());
    }
    paths
}

/// A cube: one of each card, a third of them in Scryfall's default printing, and a few
/// double-faced cards.
fn cube(images: &[PathBuf]) -> Project {
    let mut p = Project::default();
    for (i, image) in images.iter().enumerate() {
        // Every 25th card is the back face of the one before it.
        let face = i % 25 == 1;
        let number = if face { i - 1 } else { i };
        p.cards.push(CardEntry {
            name: format!("Card {i}"),
            image: image.clone(),
            copies: 1,
            set: Some("cub".into()),
            number: Some(number.to_string()),
            default_printing: i % 3 == 0,
            token: false,
            playtest: None,
        });
    }
    p
}

/// A collection: most cards once, some twice, a few as a playset, from several sets.
fn collection(images: &[PathBuf]) -> Project {
    let mut p = cube(images);
    for (i, c) in p.cards.iter_mut().enumerate() {
        c.set = Some(["m21", "neo", "dmu", "one", "mom", "woe"][i % 6].into());
        c.copies = if i % 20 == 0 {
            4
        } else if i % 10 == 0 {
            2
        } else {
            1
        };
    }
    p
}

/// About 2000 shapes on the long mat: squares, circles, stars, polygons, hearts, outlines
/// and words, some grouped in twos.
fn busy_design() -> Design {
    let mut d = Design { mat: crate::cutter::gpgl::Mat::Mat12x24, ..Design::default() };
    d.material.w = 304.8;
    d.material.h = 609.6;
    let (cols, rows) = (40, 50);
    let (cw, ch) = (d.material.w / f64::from(cols), d.material.h / f64::from(rows));
    let star = crate::design::geom::star(5.0, 5.0, 6, 0.5);
    for row in 0..rows {
        for col in 0..cols {
            let n = row * cols + col;
            let at = ((f64::from(col) + 0.5) * cw, (f64::from(row) + 0.5) * ch);
            let size = cw.min(ch) * 0.7;
            let kind = match n % 8 {
                0 => Kind::Rect { w: size, h: size * 0.8, corner: 0.5 },
                1 => Kind::Ellipse { w: size, h: size },
                2 => Kind::Star { w: size, h: size, points: 5, inner: 0.45 },
                3 => Kind::Polygon { w: size, h: size, sides: 6 },
                4 => Kind::Heart { w: size, h: size },
                5 => Kind::Path { d: crate::design::geom::fit(&star, size, size) },
                6 if n % 16 == 6 => Kind::Text(Text { size: 3.0, ..Text::new(&format!("{n}")) }),
                _ => Kind::Rect { w: size, h: size, corner: 0.0 },
            };
            let mut s = Shape::new(kind, at);
            s.rotation = f64::from(n % 7) * 5.0;
            d.add(s);
        }
    }
    let ids: Vec<u64> = d.shapes.iter().map(|s| s.id).collect();
    for pair in ids.chunks(2).step_by(5) {
        d.group(pair);
    }
    d
}

/// One frame, as the window draws it: the app, then its shapes made into triangles.
fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64, events: Vec<egui::Event>) -> Duration {
    *time += 1.0 / 60.0;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)), time: Some(*time), events, ..Default::default() };
    let start = Instant::now();
    let egui::FullOutput { shapes, pixels_per_point, mut textures_delta, .. } = ctx.run_ui(input, |ui| app.draw(ui));
    let _ = ctx.tessellate(shapes, pixels_per_point);
    let took = start.elapsed();
    // Taken, as the window would upload them.
    textures_delta.clear();
    took
}

fn frames(ctx: &egui::Context, app: &mut App, time: &mut f64, n: usize, mut events: impl FnMut(usize) -> Vec<egui::Event>) -> Vec<Duration> {
    (0..n).map(|i| frame(ctx, app, time, events(i))).collect()
}

/// Frames until the thumbnails asked for have loaded, at most `limit` seconds' worth.
fn until_thumbs_load(ctx: &egui::Context, app: &mut App, time: &mut f64, limit: f64) -> (Duration, usize) {
    let start = Instant::now();
    let mut n = 0;
    loop {
        frame(ctx, app, time, Vec::new());
        n += 1;
        if app.thumbs.loading() == 0 || start.elapsed().as_secs_f64() > limit {
            return (start.elapsed(), n);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn wheel(at: Pos2, down: f32) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(at),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -down),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

/// The thumbnails kept as textures (drawing memory), and their size in MB.
fn thumb_textures(ctx: &egui::Context) -> (usize, f64) {
    let textures = ctx.tex_manager();
    let textures = textures.read();
    let (n, bytes) = textures
        .allocated()
        .filter(|(_, m)| m.name.starts_with("thumb:"))
        .fold((0, 0), |(n, bytes), (_, m)| (n + 1, bytes + m.size[0] * m.size[1] * m.bytes_per_pixel));
    (n, bytes as f64 / 1e6)
}

/// The Cards list scrolled from top to bottom a screenful at a time, each screenful's
/// thumbnails loaded before the next, as someone looking through it would.
fn scroll_through(ctx: &egui::Context, app: &mut App, time: &mut f64, list: Pos2) -> (Duration, usize) {
    let last = app.doc().and_then(|d| d.project.cards.last()).map(|c| format!("thumb:{}", c.image.display())).unwrap_or_default();
    let at_end = |ctx: &egui::Context| ctx.tex_manager().read().allocated().any(|(_, m)| m.name == last);
    let start = Instant::now();
    let mut screens = 0;
    while !at_end(ctx) && screens < 1000 {
        frame(ctx, app, time, wheel(list, 600.0));
        // Long enough for the scroll to finish.
        frames(ctx, app, time, 20, |_| Vec::new());
        until_thumbs_load(ctx, app, time, 60.0);
        screens += 1;
    }
    (start.elapsed(), screens)
}

fn press(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

fn cards_project(name: &str, project: &Project, dir: &Path, prepared: &Path) {
    println!("\n{name}: {} entries, {} cards to print", project.cards.len(), project.total_cards());
    let path = dir.join(format!("{}.mtgproxy", name.replace(' ', "-")));
    project.save(&path).unwrap();
    time("open the file", 5, || Project::load(&path).unwrap());
    time("save the file", 5, || project.save(&path).unwrap());

    // The app, from opening the project to its first frame.
    let ctx = egui::Context::default();
    let mut t = 0.0;
    let mut app = time("open in the app, to the first frame", 1, || {
        let mut app = App::new(&ctx, vec![path.clone()]);
        // Opening a project puts it in the recent list: for the app, not for this.
        app.settings_changed_at = None;
        app.home = false;
        frame(&ctx, &mut app, &mut t, Vec::new());
        app
    });
    let (took, n) = until_thumbs_load(&ctx, &mut app, &mut t, 60.0);
    println!("{:<58} {:>10.2} ms   ({n} frames)", "thumbnails on screen loaded", took.as_secs_f64() * 1000.0);
    report("frame, Cards", &mut frames(&ctx, &mut app, &mut t, 30, |_| Vec::new()));
    let list = pos2(WINDOW.x - 150.0, WINDOW.y / 2.0);
    report("frame, Cards, scrolling the list", &mut frames(&ctx, &mut app, &mut t, 30, |_| wheel(list, 160.0)));
    let (took, n) = until_thumbs_load(&ctx, &mut app, &mut t, 60.0);
    println!("{:<58} {:>10.2} ms   ({n} frames)", "thumbnails scrolled to loaded", took.as_secs_f64() * 1000.0);
    report("frame, Cards, scrolled", &mut frames(&ctx, &mut app, &mut t, 30, |_| Vec::new()));
    let sheet = pos2(300.0, 400.0);
    report(
        "frame, Cards, pointer over the sheet",
        &mut frames(&ctx, &mut app, &mut t, 30, |i| vec![egui::Event::PointerMoved(sheet + vec2(i as f32 * 5.0, 0.0))]),
    );
    for mode in [Mode::Print, Mode::Cut] {
        app.mode = mode;
        frames(&ctx, &mut app, &mut t, 3, |_| Vec::new());
        report(&format!("frame, {}", mode.label()), &mut frames(&ctx, &mut app, &mut t, 30, |_| Vec::new()));
    }
    app.mode = Mode::Cards;
    // Turning through the sheets, the way PgDn does.
    let sheets = app.doc().map_or(0, |d| d.sheets());
    let mut turns = Vec::new();
    for s in 0..sheets.min(20) {
        if let Some(d) = app.doc_mut() {
            d.sheet = s;
        }
        turns.push(frame(&ctx, &mut app, &mut t, Vec::new()));
    }
    report("frame, Cards, turning to the next sheet", &mut turns);

    // Edits and their undo history.
    let doc = app.doc_mut().unwrap();
    let mut n = 0;
    time("edit: one card's copies (an undo step)", 20, || {
        n += 1;
        doc.edit(|p| p.cards[7].copies = 1 + n % 3);
    });
    time("undo", 20, || doc.undo());
    time("redo", 20, || doc.redo());

    // Sheets and cuts.
    time("lay out the sheets", 20, || project.layout().unwrap());
    let layout = project.layout().unwrap();
    let total = project.total_cards();
    time("cut paths for every sheet", 5, || {
        (0..layout.sheets_needed(total))
            .map(|s| {
                let slots: Vec<usize> = (0..layout.cards_on_sheet(s, total).len()).collect();
                crate::cutpaths::sheet_cut_paths(&layout, &slots, 1, 1.0).len()
            })
            .sum::<usize>()
    });
    time("cards to choose printings for", 5, || super::printings::step_targets(&project.cards, true).len());

    // The PDF: preparing the images, then again with them prepared.
    let sheets = 0..12.min(layout.sheets_needed(total));
    let opts = SheetsOptions { sheets: Some(sheets.clone()), ..SheetsOptions::default() };
    let _ = std::fs::remove_dir_all(prepared);
    let bytes =
        time(&format!("PDF of sheets 1 to {}, preparing the images", sheets.end), 1, || project.sheets_pdf("Speed", &opts, |_, _| {}).unwrap());
    time(&format!("PDF of sheets 1 to {}, images prepared before", sheets.end), 3, || project.sheets_pdf("Speed", &opts, |_, _| {}).unwrap());
    println!("{:<58} {:>10.1} MB", "  its size", bytes.len() as f64 / 1e6);

    // Thumbnails kept in drawing memory once the whole list has been looked through.
    let (took, screens) = scroll_through(&ctx, &mut app, &mut t, list);
    println!("{:<58} {:>10.2} ms   ({screens} screens)", "the list scrolled through, a screen at a time", took.as_secs_f64() * 1000.0);
    let (n, mb) = thumb_textures(&ctx);
    println!("{:<58} {:>10} ({mb:.0} MB)", "  thumbnails kept as textures", n);
    // Straight back to the top, where the thumbnails may have been let go of.
    frame(&ctx, &mut app, &mut t, wheel(list, -1.0e5));
    frames(&ctx, &mut app, &mut t, 20, |_| Vec::new());
    let (took, n) = until_thumbs_load(&ctx, &mut app, &mut t, 60.0);
    println!("{:<58} {:>10.2} ms   ({n} frames)", "  back at the top, thumbnails loaded", took.as_secs_f64() * 1000.0);
}

fn design_project(dir: &Path) {
    let design = busy_design();
    let project = Project { design: Some(design.clone()), ..Project::new_design() };
    println!("\nA design: {} shapes", design.shapes.len());
    let path = dir.join("busy.mcdesign");
    project.save(&path).unwrap();
    time("open the file", 5, || Project::load(&path).unwrap());
    time("save the file", 5, || project.save(&path).unwrap());

    let ctx = egui::Context::default();
    let mut t = 0.0;
    let mut app = time("open in the app, to the first frame", 1, || {
        let mut app = App::new(&ctx, vec![path.clone()]);
        // Opening a project puts it in the recent list: for the app, not for this.
        app.settings_changed_at = None;
        app.home = false;
        frame(&ctx, &mut app, &mut t, Vec::new());
        app
    });
    report("frame, nothing moving", &mut frames(&ctx, &mut app, &mut t, 30, |_| Vec::new()));
    let screen = |app: &App, p: (f64, f64)| app.doc().map_or(Pos2::ZERO, |d| d.view.screen(p));
    let over = |app: &App, i: usize| {
        let s = app.doc().and_then(|d| d.design()).and_then(|d| d.shapes.get((i * 37) % d.shapes.len())).map_or((0.0, 0.0), |s| (s.x, s.y));
        screen(app, s)
    };
    let points: Vec<Pos2> = (0..30).map(|i| over(&app, i)).collect();
    report("frame, pointer over the shapes", &mut frames(&ctx, &mut app, &mut t, 30, |i| vec![egui::Event::PointerMoved(points[i])]));
    let blank = screen(&app, (300.0, 640.0));
    report(
        "frame, pointer over the mat below them",
        &mut frames(&ctx, &mut app, &mut t, 30, |i| vec![egui::Event::PointerMoved(blank + vec2(i as f32, 0.0))]),
    );

    // Dragging one shape, then all of them.
    for (what, all) in [("frame, dragging a shape", false), ("frame, dragging every shape", true)] {
        if all {
            app.pending.push("edit.select_all".into());
            frame(&ctx, &mut app, &mut t, Vec::new());
            frames(&ctx, &mut app, &mut t, 3, |_| Vec::new());
            report("frame, every shape selected", &mut frames(&ctx, &mut app, &mut t, 30, |_| Vec::new()));
        }
        let from = over(&app, 3);
        frame(&ctx, &mut app, &mut t, vec![egui::Event::PointerMoved(from)]);
        frame(&ctx, &mut app, &mut t, vec![press(from, true)]);
        let mut times = frames(&ctx, &mut app, &mut t, 30, |i| vec![egui::Event::PointerMoved(from + vec2(i as f32 * 2.0, i as f32))]);
        report(what, &mut times);
        let to = from + vec2(60.0, 30.0);
        let mut done = vec![frame(&ctx, &mut app, &mut t, vec![press(to, false)])];
        report("  the frame it's let go", &mut done);
        frames(&ctx, &mut app, &mut t, 3, |_| Vec::new());
    }
    if let Some(d) = app.doc_mut() {
        d.view.selection.clear();
    }
    frames(&ctx, &mut app, &mut t, 3, |_| Vec::new());
    app.mode = Mode::Cut;
    let first = design.shapes[0].id;
    for (what, by_colour) in [("frame, Cut", false), ("frame, Cut, a mat for each colour", true)] {
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| d.by_colour = by_colour);
        }
        let mut times = vec![frame(&ctx, &mut app, &mut t, Vec::new())];
        report(&format!("{what}: the first"), &mut times);
        frames(&ctx, &mut app, &mut t, 3, |_| Vec::new());
        report(what, &mut frames(&ctx, &mut app, &mut t, 10, |_| Vec::new()));
        // A shape moved, as the arrow keys would: the first frame after it.
        let mut times = Vec::new();
        for _ in 0..3 {
            if let Some(d) = app.doc_mut() {
                d.edit_design("", 0.0, |d| d.move_by(&[first], 0.5, 0.0));
            }
            times.push(frame(&ctx, &mut app, &mut t, Vec::new()));
        }
        report(&format!("{what}, after a change"), &mut times);
    }
    if let Some(d) = app.doc_mut() {
        d.edit_design("", 0.0, |d| d.by_colour = false);
    }
    app.mode = Mode::Cards;
    frames(&ctx, &mut app, &mut t, 3, |_| Vec::new());

    let doc = app.doc_mut().unwrap();
    time("edit: move one shape (an undo step)", 20, || doc.edit_design("", 0.0, |d| d.move_by(&[first], 1.0, 0.0)));
    time("undo", 20, || doc.undo());
    time("redo", 20, || doc.redo());

    let at = crate::design::render::Placement { scale: 2.0, origin: (20.0, 20.0) };
    time("draw every shape (1240 × 1290 px)", 3, || crate::design::render::render(&design, 1240, 1290, &at, 2.0));
    time("cut plan: every piece in order", 3, || crate::design::cut::plan(&design).len());
    let settings = crate::cutter::gpgl::CutSettings::default();
    time("cut job", 3, || crate::design::cut::job(&design, &settings).map(|s| s.len()).unwrap_or(0));
    time("a mat for each colour, laid out", 3, || crate::design::mats::layout(&design).len());
    // Once a piece is moved by hand, the layout is kept with the design, and the next one
    // starts from it.
    let kept = Design { mats: crate::design::mats::layout(&design), ..design.clone() };
    time("a mat for each colour, laid out again from the last", 3, || crate::design::mats::layout(&kept).len());
}

#[test]
#[ignore = "takes a minute; run in release, see the module's notes"]
fn big_decks_and_designs() {
    let (Some(dir), Some(_)) = (std::env::var_os("MTGPP_SPEED_DIR"), crate::paths::cache_dir()) else {
        println!("Set MTGPP_SPEED_DIR and XDG_CACHE_HOME (see src/app/speed.rs).");
        return;
    };
    if std::env::var_os("XDG_CACHE_HOME").is_none() {
        println!("Set XDG_CACHE_HOME to a folder of its own (see src/app/speed.rs).");
        return;
    }
    let dir = PathBuf::from(dir);
    // MTGPP_SPEED_ONLY=cards or =design measures just those.
    let only = std::env::var("MTGPP_SPEED_ONLY").unwrap_or_default();
    if only != "design" {
        let images = card_images(&dir, 1000);
        // One image, as the app reads it.
        time("an image's size, from its header", 20, || crate::images::pixel_size(&images[1]));
        let mut i = 0;
        let _ = time("a thumbnail, decoded and made smaller", 20, || {
            i += 1;
            crate::images::thumbnail(&images[i], 560).map(|t| t.width())
        });
        let prepared = crate::images::prepared_dir().unwrap_or_default();
        cards_project("A cube", &cube(images.get(..540).unwrap_or_default()), &dir, &prepared);
        cards_project("A collection", &collection(&images), &dir, &prepared);
    }
    if only != "cards" {
        design_project(&dir);
    }
}
