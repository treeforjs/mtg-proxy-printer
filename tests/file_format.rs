//! Files saved by every released version, and by this one, open as they were saved.
//!
//! `tests/fixtures/<version>` has files each version saved with its own code: a project, its
//! settings and, from 0.2.0, a collection and a copy kept in case of a crash. `0.3.0-dev` was
//! saved while 0.3.0 was being made, before the format had its minor version, and `0.3.0` is the
//! same files as this version saves them, and the cut history, a cube downloaded for offline
//! use and the hardware checklist's results, all new in 0.3.0.
//! docs/file-format.md describes them all.
#![cfg(test)]

use std::path::{Path, PathBuf};

use magiccraft::checklist::{self, Checklist, Outcome, Results};
use magiccraft::collection::Collection;
use magiccraft::cutter::gpgl::Mat;
use magiccraft::design::guides::RulerGuide;
use magiccraft::design::{Kind as ShapeKind, Op};
use magiccraft::history::{Ended, History, JobKind};
use magiccraft::layout::Orientation;
use magiccraft::offline::{Download, Index, Of, Store};
use magiccraft::pdf::{Flip, ProxyMark};
use magiccraft::project::{Project, SheetMarks};
use magiccraft::recovery::{self, Recovered};
use magiccraft::scryfall::Prefer;
use magiccraft::settings::Settings;
use magiccraft::texture::{Area, Foil, Pattern};

fn fixtures(version: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(version)
}

/// A new empty folder for one use: tests run at the same time, and two may ask for the
/// same name.
fn scratch(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("magiccraft-file-format-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn settings(version: &str) -> Settings {
    Settings::from_text(&std::fs::read_to_string(fixtures(version).join("settings.json")).unwrap()).unwrap()
}

fn collection(version: &str) -> Collection {
    Collection::from_text(&std::fs::read_to_string(fixtures(version).join("collection.json")).unwrap()).unwrap()
}

/// The crash copy in a version's fixtures, recovered as the app does when it starts.
fn recovered(version: &str) -> Recovered {
    let dir = scratch(&format!("recovery-{version}"));
    for f in std::fs::read_dir(fixtures(version).join("recovery")).unwrap().flatten() {
        std::fs::copy(f.path(), dir.join(f.file_name())).unwrap();
    }
    let mut found = recovery::take_orphans(&dir);
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(found.len(), 1, "{version}");
    found.pop().unwrap()
}

/// A project as the app read it before files had a minor version: straight into the
/// project, with nothing brought up to date.
fn as_read_before(path: &Path) -> Project {
    let mut p: Project = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let dir = path.parent().unwrap();
    for c in &mut p.cards {
        if c.image.is_relative() {
            c.image = dir.join(&c.image);
        }
    }
    p
}

/// Saved again by this version, the file reads back the same, and an older one is kept.
fn saves_again_the_same(path: &Path) {
    let name = path.file_name().unwrap();
    let dir = scratch(&format!("again-{}", name.to_string_lossy()));
    let copy = dir.join(name);
    std::fs::copy(path, &copy).unwrap();
    let p = Project::load(&copy).unwrap();
    let kept = p.save(&copy).unwrap();
    assert_eq!(Project::load(&copy).unwrap(), p, "{}", path.display());
    let text = std::fs::read_to_string(&copy).unwrap();
    assert!(text.starts_with("{\n  \"format\": 2,\n  \"format_minor\": 0,\n"), "{text}");
    let kept = kept.unwrap();
    assert_eq!(std::fs::read(&kept).unwrap(), std::fs::read(path).unwrap(), "the older file as it was");
    assert_eq!(Project::load(&kept).unwrap(), p, "and it still opens");
    assert_eq!(p.save(&copy).unwrap(), None, "kept the first time only");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn projects_saved_by_0_1_0_open() {
    let path = fixtures("0.1.0").join("izzet-tempo.mtgproxy");
    let p = Project::load(&path).unwrap();
    assert_eq!(p, as_read_before(&path));
    let names: Vec<&str> = p.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Sol Ring", "Lightning Bolt", "Counterspell", "Delver of Secrets", "Insectile Aberration", "Treasure", "forest full art"]);
    let bolt = &p.cards[1];
    assert_eq!((bolt.copies, bolt.printing().as_deref(), bolt.default_printing), (4, Some("2XM 141"), true));
    assert!(p.cards[5].token && !p.cards[0].token);
    assert_eq!(p.cards[0].image, PathBuf::from("/home/player/.cache/magiccraft/scryfall/c21-263-0.png"));
    assert_eq!(p.cards[6].image, fixtures("0.1.0").join("images/forest_full-art.png"), "beside the project");
    let l = &p.layout;
    assert_eq!((l.paper.as_str(), l.orientation, l.card.as_str()), ("a4", Orientation::Landscape, "mtg"));
    assert_eq!((l.corner_radius_mm, l.bleed_mm, l.gap_mm, l.printer_margin_mm), (Some(2.5), 1.5, 3.0, 4.0));
    assert!(p.cut_lines);
    // 0.1.0 printed both faces of a double-faced card as cards of their own, and still does.
    assert!(!p.two_sided_faces);
    assert_eq!(p.total_cards(), 17);
    assert_eq!(p.proxy_mark, ProxyMark::Off);
    assert!(p.progress.is_empty() && p.source.is_none() && p.design.is_none() && p.texture.is_none());
    assert!(p.unknown.is_empty());
    saves_again_the_same(&path);
}

#[test]
fn settings_saved_by_0_1_0_open() {
    let s = settings("0.1.0");
    assert_eq!((s.cut.force, s.cut.speed, s.cut.depth, s.cut.passes), (27, 8, 6, 2));
    assert_eq!((s.cut.offset_x_mm, s.cut.offset_y_mm, s.cut.stretch), (0.35, -0.2, [0.001, -0.0005, 0.0002, 0.0008]));
    assert_eq!(s.print.printer, "EPSON_ET_2980_Series");
    assert_eq!((s.print.paper.name.as_str(), s.print.paper.media_type.as_str()), ("Matte card stock", "photographic-matte"));
    assert_eq!((s.print.paper.color.brightness, s.print.paper.color.saturation), (8, 12));
    assert_eq!(s.print.papers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Copy paper"]);
    assert!(s.print.backs.enabled);
    assert_eq!((s.print.backs.flip, s.print.backs.nudge_x_mm, s.print.backs.nudge_y_mm), (Flip::SideToSide, 0.4, -0.6));
    assert_eq!(s.theme.appearance, craft_ui::Appearance::Dark);
    assert_eq!(s.recent, [PathBuf::from("/home/player/Decks/Izzet Tempo.mtgproxy"), PathBuf::from("/home/player/Decks/Burn.mtgproxy")]);
    assert!(s.skip_basics && !s.skip_owned);
    // What came after 0.1.0 starts as it does for anyone.
    assert!(s.materials.is_empty() && s.foil_stylus.is_empty() && !s.pause_after_marks && s.stock.is_empty());
    // Saved again, they read back the same, and an older version can still read them: the
    // version only adds two fields.
    let text = s.to_text().unwrap();
    assert!(text.starts_with("{\n  \"format\": 1,\n  \"format_minor\": 1,\n"));
    assert_eq!(Settings::from_text(&text).unwrap(), s);
}

#[test]
fn projects_saved_by_0_2_0_open() {
    let path = fixtures("0.2.0").join("izzet-murktide.mtgproxy");
    let p = Project::load(&path).unwrap();
    assert_eq!(p, as_read_before(&path));
    assert_eq!(p.cards.len(), 8);
    assert_eq!(p.cards[0].name, "Ragavan, Nimble Pilferer");
    // The back face prints behind its front, so it isn't counted on its own.
    assert!(p.two_sided_faces && p.prints_behind(3) && p.back_face_of(2) == Some(3));
    assert_eq!(p.total_cards(), 17);
    assert_eq!(p.cards[6].image, fixtures("0.2.0").join("images/island_full-art.png"));
    let made = p.cards[7].playtest.as_ref().unwrap();
    assert_eq!(
        (made.name.as_str(), made.cost.as_str(), made.type_line.as_str(), made.pt.as_str()),
        ("Sprite Courier", "{1}{U}", "Creature — Faerie", "1/1")
    );
    assert_eq!(made.text, "Flying\nWhen Sprite Courier enters, draw a card.");
    assert_eq!(made.art.as_deref(), Some(Path::new("/home/player/Pictures/courier-art.jpg")));
    assert_eq!((p.layout.orientation, p.layout.reg_length_mm, p.layout.corner_radius_mm), (Orientation::Portrait, 15.0, None));
    assert_eq!(p.proxy_mark, ProxyMark::Back);
    assert_eq!(p.progress, [SheetMarks { front: true, back: true, cut: true }, SheetMarks { front: true, back: false, cut: false }]);
    let source = p.source.as_ref().unwrap();
    assert_eq!(source.from, "https://moxfield.com/decks/Wq3mXy9bTkuB0rQ1cZ7a2g");
    assert!(source.skip_basics && source.skip_owned && source.printing.regular_frame);
    assert_eq!(source.printing.prefer, Prefer::Oldest);
    assert!(p.design.is_none() && p.texture.is_none() && p.unknown.is_empty());
    saves_again_the_same(&path);
}

#[test]
fn settings_collections_and_crash_copies_saved_by_0_2_0_open() {
    let s = settings("0.2.0");
    assert_eq!((s.print.paper.price, s.print.papers[0].price), (0.32, 0.02));
    assert_eq!((s.print.ink.set_price, s.print.ink.set_pages), (59.99, 4500));
    assert_eq!(s.theme.appearance, craft_ui::Appearance::Dim);
    assert!(s.skip_owned && s.printing.regular_frame && s.printing.prefer == Prefer::Newest);
    assert!(s.setup.cutter_found && s.setup.test_cut && s.setup.calibrated && !s.setup.backs_aligned);
    assert!(s.updates.off);

    let c = collection("0.2.0");
    assert_eq!(c.total(), 7);
    assert_eq!(c.cards.get("delver of secrets"), Some(&2));
    assert_eq!(c.cards.get("ragavan, nimble pilferer"), Some(&1));

    let r = recovered("0.2.0");
    assert_eq!(r.path.as_deref(), Some(Path::new("/home/player/Decks/Izzet Murktide.mtgproxy")));
    assert_eq!(r.name, None);
    let names: Vec<&str> = r.project.cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Ragavan, Nimble Pilferer", "Lightning Bolt"]);
    assert_eq!(r.project.proxy_mark, ProxyMark::Back);
}

#[test]
fn projects_and_designs_saved_while_0_3_0_was_made_open() {
    let cards = fixtures("0.3.0-dev").join("gleaming-dragons.mtgproxy");
    let p = Project::load(&cards).unwrap();
    assert_eq!(p, as_read_before(&cards));
    assert_eq!(p.cards.len(), 4);
    let t = p.texture.as_ref().unwrap();
    assert_eq!((t.foil, t.pattern, t.area, t.detail, t.spacing), (Foil::GoldLaminate, Pattern::Hammered, Area::Gold, 4, 1.4));
    assert_eq!(p.proxy_mark, ProxyMark::Front);
    saves_again_the_same(&cards);

    let path = fixtures("0.3.0-dev").join("birthday.mcdesign");
    let p = Project::load(&path).unwrap();
    assert_eq!(p, as_read_before(&path));
    assert!(p.is_design() && p.cards.is_empty());
    let d = p.design.as_ref().unwrap();
    assert_eq!((d.mat, d.material.w, d.material.h, d.inches, d.snap), (Mat::Mat12x24, 304.8, 609.6, true, false));
    assert_eq!((d.bleed, d.by_colour, d.cut_material.as_deref(), d.pages), (2.0, true, Some("card-stock"), 1));
    assert_eq!(d.guides.lines, [RulerGuide::X(152.4), RulerGuide::Y(76.2)]);
    assert!(d.guides.locked && !d.guides.hidden);
    let names: Vec<&str> = d.shapes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Square",
            "Circle",
            "Star",
            "Heart",
            "Line",
            "Rectangle",
            "Happy birthday",
            "Picture",
            "Union",
            "Pentagon",
            "Triangle",
            "Triangle 2",
            "Tuck box",
            "Tuck box folds"
        ]
    );
    let shape = |name: &str| d.shapes.iter().find(|s| s.name == name).unwrap();
    assert!(shape("Square").group.is_some() && shape("Square").group == shape("Circle").group);
    let star = shape("Star");
    assert_eq!((star.rotation, star.sx, star.sy, star.print), (15.0, 1.2, 1.0, true));
    assert_eq!(star.warp.map(|w| w.amount), Some(35.0));
    assert_eq!(star.pattern.as_ref().map(|p| p.angle), Some(30.0));
    assert_eq!((shape("Heart").op, shape("Heart").hatch.map(|h| h.crosshatch)), (Op::Draw, Some(true)));
    assert_eq!(shape("Line").op, Op::Score);
    assert_eq!(shape("Rectangle").op, Op::Perforate { cut: 2.0, gap: 1.0 });
    assert!(shape("Rectangle").locked && shape("Pentagon").hidden);
    let ShapeKind::Text(text) = &shape("Happy birthday").kind else { panic!("text") };
    assert_eq!((text.text.as_str(), text.font.as_str(), text.size, text.curve), ("Happy birthday", "Hershey Sans", 12.0, 90.0));
    let ShapeKind::Image(picture) = &shape("Picture").kind else { panic!("picture") };
    assert_eq!(picture.px, [8, 8]);
    assert!(picture.image().is_some(), "the picture inside the file still decodes");
    assert_eq!(shape("Union").made_from.len(), 2);
    assert_eq!(shape("Triangle").attach, shape("Triangle 2").attach);
    assert_eq!(shape("Tuck box folds").op, Op::Score);
    saves_again_the_same(&path);

    let s = settings("0.3.0-dev");
    assert_eq!(s.materials.len(), 1);
    assert_eq!((s.materials[0].name.as_str(), s.cut_material.as_deref()), ("Shimmer card", Some("own-1")));
    assert_eq!(s.print.paper.material.as_deref(), Some("card-stock-textured"));
    assert_eq!((s.foil_stylus[0].foil, s.foil_stylus[0].force, s.foil_stylus[0].passes), (Foil::GoldLaminate, 18, 2));
    assert_eq!(s.stylus.tool_holder, 2);
    assert!(s.pause_after_marks);
    assert_eq!(collection("0.3.0-dev").total(), 4);
    let r = recovered("0.3.0-dev");
    assert_eq!((r.path, r.name.as_deref()), (None, Some("Birthday card")));
    assert_eq!(r.project.design.as_ref().map(|d| d.shapes.len()), Some(3));
}

/// What this version saves is what `tests/fixtures/0.3.0` has, byte for byte: a change to it
/// is a change to the format, to describe in docs/file-format.md (and, if an older version
/// would misread it, a new version of the format).
#[test]
fn files_are_saved_as_this_version_saves_them() {
    let (dev, now) = (fixtures("0.3.0-dev"), fixtures("0.3.0"));
    let dir = scratch("now");
    for name in ["gleaming-dragons.mtgproxy", "birthday.mcdesign"] {
        Project::load(&dev.join(name)).unwrap().save(&dir.join(name)).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(name)).unwrap(), std::fs::read_to_string(now.join(name)).unwrap(), "{name}");
        assert_eq!(Project::load(&now.join(name)).unwrap(), Project::load(&dev.join(name)).unwrap(), "{name}");
    }
    let text = |name: &str| std::fs::read_to_string(now.join(name)).unwrap();
    assert_eq!(settings("0.3.0-dev").to_text().unwrap(), text("settings.json"));
    assert_eq!(settings("0.3.0"), settings("0.3.0-dev"));
    assert_eq!(collection("0.3.0-dev").to_text().unwrap(), text("collection.json"));
    assert_eq!(collection("0.3.0"), collection("0.3.0-dev"));
    let r = recovered("0.3.0");
    assert_eq!(r, recovered("0.3.0-dev"));
    recovery::write(&dir, 2, &r).unwrap();
    let mine = dir.join(format!("{}-2.json", std::process::id()));
    assert_eq!(std::fs::read_to_string(mine).unwrap(), text("recovery/51877-2.json"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_cut_history_saved_by_0_3_0_opens() {
    let path = fixtures("0.3.0").join("history.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let h = History::from_text(&text).unwrap();
    assert_eq!(h.jobs.len(), 4);
    let first = &h.jobs[0];
    assert_eq!((first.id, first.kind, first.what.as_str(), first.took, first.ended), (1, JobKind::Cut, "Mat 1 of 2", 252, Ended::Finished));
    assert_eq!(first.file.as_deref(), Some(Path::new("/home/player/Designs/Birthday.mcdesign")));
    assert_eq!(first.material.as_ref().map(|m| m.id.as_str()), Some("card-stock"));
    assert_eq!(
        first.steps.iter().map(|s| (s.doing.as_str(), s.force, s.depth)).collect::<Vec<_>>(),
        [("Scoring the folds", 10, Some(1)), ("Cutting", 27, Some(7))]
    );
    assert_eq!(first.blade.as_ref().map(|b| (b.force, b.depth, b.passes)), Some((27, 7, 2)));
    assert!(first.note.starts_with("Clean"));
    assert_eq!(h.jobs[1].ended, Ended::Stopped);
    assert_eq!((h.jobs[2].ended, h.jobs[2].name.as_str(), h.jobs[2].file.is_none()), (Ended::Failed, "", true));
    assert!(h.jobs[2].problem.starts_with("No Silhouette cutter found"));
    let print = &h.jobs[3];
    assert_eq!(
        (print.kind, print.paper.as_deref(), print.steps.is_empty(), print.blade.is_none()),
        (JobKind::Print, Some("Matte card stock"), true, true)
    );
    // This version saves it as it is, and saving it again over itself keeps no copy.
    assert_eq!(h.to_text().unwrap(), text);
    let dir = scratch("history");
    let copy = dir.join("history.json");
    std::fs::copy(&path, &copy).unwrap();
    h.save_to(&copy).unwrap();
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), text);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_cube_downloaded_by_0_3_0_opens() {
    let path = fixtures("0.3.0").join("offline").join("cube-pauper-goblins.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let d = Download::from_text(&text).unwrap();
    assert_eq!(
        (d.of, d.key.as_str(), d.name.as_str(), d.at, d.complete, d.tokens),
        (Of::Cube, "pauper-goblins", "Pauper Goblins", 1796000000, true, true)
    );
    assert_eq!(d.list.iter().map(|l| l.count).sum::<u32>(), 5);
    assert_eq!(d.cards.len(), 5);
    let delver = &d.cards[2];
    assert_eq!(delver.faces().iter().map(|f| f.cache_name()).collect::<Vec<_>>(), ["isd-51-0.png", "isd-51-1.png"]);
    assert_eq!(d.cards[1].parts, [d.cards[4].id.clone()]);
    assert!(d.cards[4].token && d.cards[3].promo && d.cards[3].special_frame && !d.cards[0].promo);
    assert_eq!(d.file_name(), "cube-pauper-goblins.json");
    // What's in it is found by the cube's id, a card's name or either face's.
    let index = Index::of(std::slice::from_ref(&d));
    let cube = index.cube("pauper-goblins").unwrap();
    assert_eq!((cube.title.as_deref(), cube.cards.len()), (Some("Pauper Goblins"), 4));
    assert_eq!(index.printings("Insectile Aberration").unwrap().cards[0].printing(), "ISD 51");
    assert_eq!(index.tokens_for(&[("m12".into(), "125".into())]).len(), 1);
    // This version saves it as it is.
    assert_eq!(d.to_text().unwrap(), text);
    let dir = scratch("offline");
    let store = Store::at(&dir);
    let saved = store.save(&d).unwrap();
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), text);
    assert_eq!(store.list().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_checklist_results_saved_by_0_3_0_open() {
    let path = fixtures("0.3.0").join("hardware-checklist.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let r = Results::from_text(&text).unwrap();
    assert_eq!(r.at, "test-cut");
    let outcome = |id: &str| r.step(id).and_then(|s| s.outcome);
    assert_eq!(
        [outcome("test-cut"), outcome("dry-runs"), outcome("long-mat"), outcome("a-step-since-taken-out")],
        [Some(Outcome::Passed), Some(Outcome::Failed), Some(Outcome::Skipped), None]
    );
    let cut = r.step("test-cut").unwrap();
    assert_eq!((cut.done.len(), cut.value("Width (across the mat) / Measured"), cut.changed), (3, "63.1", 1797298000));
    assert!(cut.value("Notes").starts_with("Clean all round"));
    // In the checklist as it's built in: its ticks and numbers, and the step it no longer has
    // at the end.
    let list = Checklist::built_in();
    let md = checklist::markdown(list, &r, checklist::TEXT, "");
    assert!(md.contains("**Result:** Passed"), "{md}");
    assert!(md.contains("| Width (across the mat) | 63.0 mm | 63.1 |"), "{md}");
    assert!(md.contains("Firmware: **1.00**"), "{md}");
    assert!(md.contains("Sheet 1 over Bluetooth: **14** min  Stops between pieces: **No**"), "{md}");
    assert!(md.contains("- [x] **CUPS**, to print."), "{md}");
    assert!(md.contains("## Results for steps the checklist no longer has"), "{md}");
    let json = checklist::json(list, &r, "0.3.0", "2026-12-15");
    let steps = json["steps"].as_array().unwrap();
    let test_cut = steps.iter().find(|s| s["id"] == "test-cut").unwrap();
    assert_eq!((test_cut["number"].as_str(), test_cut["outcome"].as_str()), (Some("1.3"), Some("passed")));
    // This version saves it as it is, and saving it again over itself keeps no copy.
    assert_eq!(r.to_text().unwrap(), text);
    let dir = scratch("checklist");
    let copy = dir.join("hardware-checklist.json");
    std::fs::copy(&path, &copy).unwrap();
    r.save_to(&copy).unwrap();
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), text);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_newer_version_is_refused_with_a_plain_message() {
    let dir = scratch("newer");
    let file = dir.join("future.mtgproxy");
    std::fs::write(&file, r#"{"format": 3, "format_minor": 0, "cards": [], "hologram": true}"#).unwrap();
    let said = Project::load(&file).unwrap_err().to_string();
    assert_eq!(said, format!("{} was saved by a newer version of MagicCraft. Update MagicCraft to open it.", file.display()));
    // A newer minor version opens, and saves with what it added.
    std::fs::write(&file, r#"{"format": 2, "format_minor": 4, "cards": [{"name": "Opt", "image": "opt.png", "copies": 1}], "hologram": true}"#)
        .unwrap();
    let mut p = Project::load(&file).unwrap();
    assert_eq!(p.cards.len(), 1);
    p.cut_lines = true;
    assert_eq!(p.save(&file).unwrap(), Some(dir.join("future.format-2.4-backup.mtgproxy")));
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!((saved["format_minor"].as_u64(), saved["hologram"].as_bool(), saved["cut_lines"].as_bool()), (Some(0), Some(true), Some(true)));
    let _ = std::fs::remove_dir_all(dir);
}
