//! The keyboard: the commands' keys, moving between the open tabs, and the ring round
//! whatever has the focus, so Tab can be followed anywhere.

use egui::{Context, CornerRadius, Event, KeyboardShortcut, Stroke, StrokeKind, Ui};

use craft_ui::Tokens;
use craft_ui::tokens::{radius, space};

use super::App;
use super::commands::{COMMANDS, Mode};

/// How many of Ctrl, Alt and Shift a shortcut holds down.
fn held(s: &KeyboardShortcut) -> u8 {
    u8::from(s.modifiers.command || s.modifiers.ctrl) + u8::from(s.modifiers.alt) + u8::from(s.modifiers.shift)
}

/// Every command's keys, those holding down more first: egui lets a key with Shift held
/// stand for the same key without it, so Ctrl+Shift+N has to be looked for before Ctrl+N.
fn all_keys() -> Vec<(KeyboardShortcut, &'static str)> {
    let mut keys: Vec<(KeyboardShortcut, &'static str)> =
        COMMANDS.iter().flat_map(|c| c.shortcut.iter().chain(c.also).map(move |s| (*s, c.id))).collect();
    keys.sort_by_key(|(s, _)| std::cmp::Reverse(held(s)));
    keys
}

impl App {
    /// Whether a command's keys work where the keyboard is now: a design's one-key tools and
    /// shapes only while its canvas is showing.
    fn keys_work(&self, id: &str, s: &KeyboardShortcut) -> bool {
        let plain = !(s.modifiers.command || s.modifiers.ctrl || s.modifiers.alt);
        !plain || !id.starts_with("design.") || (self.designing() && !self.home && self.mode == Mode::Cards)
    }

    /// Run the commands whose keys were pressed this frame. Not while typing in a field, nor
    /// under a dialog; a button or a list with the focus leaves them working.
    pub(super) fn handle_shortcuts(&mut self, ctx: &Context) {
        if ctx.text_edit_focused() || ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        if !ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { pressed: true, .. }))) {
            return;
        }
        for (s, id) in all_keys() {
            if self.command_enabled(id) && self.keys_work(id, &s) && ctx.input_mut(|i| i.consume_shortcut(&s)) {
                self.pending.push(id.to_owned());
            }
        }
    }

    /// Go to the next open tab, or with `back` the one before, Home counting as the first.
    pub(super) fn next_tab(&mut self, back: bool) {
        let n = self.docs.len() + 1;
        let at = if self.home { 0 } else { self.active.min(n - 2) + 1 };
        let to = if back { (at + n - 1) % n } else { (at + 1) % n };
        if to == 0 {
            self.home = true;
        } else {
            self.active = to - 1;
            self.home = false;
        }
    }
}

/// Scroll what's just been tabbed to into view, when it's in the scrolled `ui` (called at the
/// end of a scroll area's contents): egui leaves a focused button below the fold otherwise.
pub(super) fn follow_focus(ui: &Ui) {
    let Some(id) = ui.ctx().memory(|m| m.focused()) else { return };
    let Some(r) = ui.ctx().read_response(id) else { return };
    if r.gained_focus() && ui.min_rect().contains_rect(r.rect) {
        ui.scroll_to_rect(r.rect.expand(space::SM), None);
    }
}

/// A ring round whatever has the keyboard focus, in the theme's focus colour, the same as
/// craft-ui draws round its own buttons. Text fields show their caret instead.
pub(super) fn focus_ring(ctx: &Context, t: &Tokens) {
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    if ctx.text_edit_focused() {
        return;
    }
    let Some(r) = ctx.read_response(id) else { return };
    if !r.interact_rect.is_positive() {
        return;
    }
    let painter = ctx.layer_painter(r.layer_id).with_clip_rect(r.interact_rect.expand(4.0));
    painter.rect_stroke(r.rect.expand(2.0), CornerRadius::same(radius::MD + 2), Stroke::new(2.0, t.focus), StrokeKind::Outside);
}

#[cfg(test)]
pub(super) mod tests {
    use egui::{Event, Key, Modifiers, Pos2, Rect, vec2};

    use super::super::App;
    use super::super::commands::Mode;
    use crate::design::Design;

    /// A key pressed with `modifiers`.
    pub fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// One frame with these events, the keys' modifiers held down through it.
    pub fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64, events: Vec<Event>) {
        *time += 0.05;
        let modifiers = events.iter().find_map(|e| if let Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None }).unwrap_or_default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            time: Some(*time),
            events: std::iter::once(Event::ModifiersChanged(modifiers)).chain(events).collect(),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn keys(ctx: &egui::Context, app: &mut App, time: &mut f64, events: &[Event]) {
        for e in events {
            frame(ctx, app, time, vec![e.clone()]);
            frame(ctx, app, time, Vec::new());
        }
    }

    fn design(app: &App) -> &Design {
        app.doc().and_then(|d| d.design()).unwrap()
    }

    fn app() -> (egui::Context, App, f64) {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        let mut time = 0.0;
        frame(&ctx, &mut app, &mut time, Vec::new());
        (ctx, app, time)
    }

    /// In every appearance, the focus ring stands out from whatever it's drawn on (3:1, as
    /// WCAG AA asks of a control's outline), and the app's own text colours read on what they're
    /// drawn on (4.5:1).
    #[test]
    fn focus_ring_and_text_meet_wcag_aa() {
        use craft_ui::{Density, Mode as Look, Tokens, contrast};
        for look in [Look::Light, Look::Warm, Look::Dim, Look::Dark, Look::HighContrast] {
            let t = Tokens::new(look, Density::Comfortable);
            let under = [
                ("bg", t.bg),
                ("surface", t.surface),
                ("surface_raised", t.surface_raised),
                ("field", t.field),
                ("hover", t.hover),
                ("pressed", t.pressed),
                ("accent_soft", t.accent_soft),
            ];
            for (name, c) in under {
                let r = contrast(t.focus, c);
                assert!(r >= 3.0, "{look:?}: the focus ring on {name} is {r:.2}:1");
            }
            // Dialogs are on surface_raised; errors and warnings are written in their colours.
            for (name, c) in [("danger", t.danger), ("warning", t.warning)] {
                let r = contrast(c, t.surface_raised);
                assert!(r >= 4.5, "{look:?}: {name} text in a dialog is {r:.2}:1");
            }
            let r = contrast(super::super::canvas::note_colour(&t), t.hover);
            assert!(r >= 4.5, "{look:?}: a card's note is {r:.2}:1");
            let r = contrast(t.text_on_accent, t.accent);
            assert!(r >= 4.5, "{look:?}: a badge's number on the accent is {r:.2}:1");
        }
    }

    const CTRL: Modifiers = Modifiers::COMMAND;
    const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

    #[test]
    fn keys_holding_more_down_win() {
        let (ctx, mut app, mut time) = app();
        keys(&ctx, &mut app, &mut time, &[press(Key::N, CTRL_SHIFT)]);
        assert_eq!(app.docs.len(), 1);
        assert!(app.designing(), "Ctrl+Shift+N is a new design, not a new project");
        keys(&ctx, &mut app, &mut time, &[press(Key::N, CTRL)]);
        assert_eq!(app.docs.len(), 2);
        assert!(!app.designing());
    }

    #[test]
    fn tools_shapes_and_steps_have_keys() {
        let (ctx, mut app, mut time) = app();
        // A key on its own does nothing to a design that isn't showing.
        keys(&ctx, &mut app, &mut time, &[press(Key::Num1, Modifiers::NONE)]);
        assert!(app.docs.is_empty());
        keys(&ctx, &mut app, &mut time, &[press(Key::N, CTRL_SHIFT)]);
        let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::T];
        let presses: Vec<Event> = digits.iter().map(|k| press(*k, Modifiers::NONE)).collect();
        keys(&ctx, &mut app, &mut time, &presses);
        assert_eq!(design(&app).shapes.len(), 7, "a square, circle, triangle, star, heart, line and text");
        // New text is ready to type in: P is a letter in it until Escape leaves the field.
        assert!(ctx.text_edit_focused());
        keys(&ctx, &mut app, &mut time, &[press(Key::Escape, Modifiers::NONE)]);
        assert!(!ctx.text_edit_focused());
        let tool = |app: &App| app.doc().map(|d| format!("{:?}", d.view.drawing.tool)).unwrap_or_default();
        keys(&ctx, &mut app, &mut time, &[press(Key::P, Modifiers::NONE)]);
        assert_eq!(tool(&app), "Pen");
        keys(&ctx, &mut app, &mut time, &[press(Key::F, Modifiers::NONE)]);
        assert_eq!(tool(&app), "Freehand");
        keys(&ctx, &mut app, &mut time, &[press(Key::V, Modifiers::NONE)]);
        assert_eq!(tool(&app), "Select");
        keys(&ctx, &mut app, &mut time, &[press(Key::Num3, Modifiers::ALT)]);
        assert_eq!(app.mode, Mode::Cut);
        // The Cut step has no rail: its keys rest.
        keys(&ctx, &mut app, &mut time, &[press(Key::Num1, Modifiers::NONE)]);
        assert_eq!(design(&app).shapes.len(), 7);
        keys(&ctx, &mut app, &mut time, &[press(Key::Num1, Modifiers::ALT)]);
        assert_eq!(app.mode, Mode::Cards);
        keys(&ctx, &mut app, &mut time, &[press(Key::Home, Modifiers::ALT)]);
        assert!(app.home);
    }

    #[test]
    fn tabs_go_round_with_home_first() {
        let (ctx, mut app, mut time) = app();
        app.new_project();
        app.new_project();
        assert_eq!((app.home, app.active), (false, 1));
        keys(&ctx, &mut app, &mut time, &[press(Key::PageDown, CTRL)]);
        assert!(app.home, "past the last tab is Home");
        keys(&ctx, &mut app, &mut time, &[press(Key::Tab, CTRL)]);
        assert_eq!((app.home, app.active), (false, 0));
        keys(&ctx, &mut app, &mut time, &[press(Key::Tab, CTRL_SHIFT), press(Key::PageUp, CTRL)]);
        assert_eq!((app.home, app.active), (false, 1));
    }

    #[test]
    fn arrows_nudge_delete_removes_and_escape_lets_go() {
        let (ctx, mut app, mut time) = app();
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time, Vec::new());
        let at = |app: &App| design(app).shapes.first().map(|s| (s.x, s.y)).unwrap();
        let (x, y) = at(&app);
        keys(&ctx, &mut app, &mut time, &[press(Key::ArrowRight, Modifiers::NONE), press(Key::ArrowDown, Modifiers::SHIFT)]);
        let (x2, y2) = at(&app);
        assert!((x2 - x - 1.0).abs() < 1e-9 && (y2 - y - 10.0).abs() < 1e-9, "1 mm right, 10 mm down: {x},{y} to {x2},{y2}");
        keys(&ctx, &mut app, &mut time, &[press(Key::Escape, Modifiers::NONE)]);
        assert!(app.doc().is_some_and(|d| d.view.selection.is_empty()));
        keys(&ctx, &mut app, &mut time, &[press(Key::A, CTRL), press(Key::Delete, Modifiers::NONE)]);
        assert!(design(&app).shapes.is_empty());
    }

    /// Tab reaches the buttons and Enter presses them, and the keys still work with a button
    /// focused; on the canvas, the arrows move the selection rather than the focus.
    #[test]
    fn tab_moves_the_focus_and_enter_presses() {
        let (ctx, mut app, mut time) = app();
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time, Vec::new());
        // Home is the first thing Tab comes to; Enter on it goes Home.
        keys(&ctx, &mut app, &mut time, &[press(Key::Tab, Modifiers::NONE)]);
        assert!(ctx.memory(|m| m.focused()).is_some());
        keys(&ctx, &mut app, &mut time, &[press(Key::Enter, Modifiers::NONE)]);
        assert!(app.home);
        keys(&ctx, &mut app, &mut time, &[press(Key::Num1, Modifiers::ALT)]);
        assert!(!app.home, "keys work with a button focused");
        // Tab on until the canvas has the focus, then nudge.
        let mut on_canvas = false;
        for _ in 0..40 {
            keys(&ctx, &mut app, &mut time, &[press(Key::Tab, Modifiers::NONE)]);
            let focused = ctx.memory(|m| m.focused());
            if focused.is_some_and(|f| ctx.read_response(f).is_some_and(|r| r.rect.width() > 400.0 && r.rect.height() > 400.0)) {
                on_canvas = true;
                break;
            }
        }
        assert!(on_canvas, "Tab comes to the canvas");
        let focused = ctx.memory(|m| m.focused());
        let before = design(&app).shapes.first().map(|s| s.x);
        keys(&ctx, &mut app, &mut time, &[press(Key::ArrowLeft, Modifiers::NONE)]);
        assert_eq!(ctx.memory(|m| m.focused()), focused, "the canvas keeps the focus");
        let after = design(&app).shapes.first().map(|s| s.x);
        assert!(before.zip(after).is_some_and(|(b, a)| (b - a - 1.0).abs() < 1e-9), "{before:?} {after:?}");
    }

    /// The palette's Escape closes it and leaves the selection alone.
    #[test]
    fn escape_closes_the_palette_first() {
        let (ctx, mut app, mut time) = app();
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time, Vec::new());
        keys(&ctx, &mut app, &mut time, &[press(Key::K, CTRL)]);
        assert!(app.palette.open);
        keys(&ctx, &mut app, &mut time, &[press(Key::Escape, Modifiers::NONE)]);
        assert!(!app.palette.open);
        assert!(app.doc().is_some_and(|d| d.view.selection.len() == 1));
    }

    /// Escape closes every dialog, and the keys under it rest while it's open.
    #[test]
    fn escape_closes_dialogs() {
        let dir = std::env::temp_dir().join(format!("mtgpp-esc-{}", std::process::id()));
        let project = super::super::tests::demo_project(&dir);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        let mut time = 0.0;
        frame(&ctx, &mut app, &mut time, Vec::new());
        app.doc_mut().unwrap().selected = Some(0);
        let open = |ctx: &egui::Context| ctx.memory(|m| m.top_modal_layer().is_some());
        let dialogs = [
            "cards.add_deck",
            "cards.export_list",
            "app.settings",
            "help.workflow",
            "cards.make_card",
            "file.new_design",
            "design.add_text",
            "design.from_list",
        ];
        for id in dialogs {
            app.pending.push(id.into());
            frame(&ctx, &mut app, &mut time, Vec::new());
            frame(&ctx, &mut app, &mut time, Vec::new());
            // A design with words in it, for making one for each line.
            if matches!(id, "file.new_design" | "design.add_text") {
                continue;
            }
            assert!(open(&ctx), "{id} opens a dialog");
            let tabs = app.docs.len();
            keys(&ctx, &mut app, &mut time, &[press(Key::N, CTRL)]);
            assert_eq!(app.docs.len(), tabs, "{id}: Ctrl+N rests under the dialog");
            keys(&ctx, &mut app, &mut time, &[press(Key::Escape, Modifiers::NONE)]);
            assert!(!open(&ctx), "Escape closes {id}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Up and down the sheet with the arrows, once the sheet has the focus.
    #[test]
    fn arrows_choose_cards_on_the_sheet() {
        let dir = std::env::temp_dir().join(format!("mtgpp-keys-{}", std::process::id()));
        let project = super::super::tests::demo_project(&dir);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        let mut time = 0.0;
        frame(&ctx, &mut app, &mut time, Vec::new());
        let sheet = ctx.memory(|m| m.focused());
        assert!(sheet.is_none());
        let mut found = false;
        for _ in 0..40 {
            keys(&ctx, &mut app, &mut time, &[press(Key::Tab, Modifiers::NONE)]);
            if ctx.memory(|m| m.focused()).is_some_and(|f| ctx.read_response(f).is_some_and(|r| r.rect.height() > 300.0)) {
                found = true;
                break;
            }
        }
        assert!(found, "Tab comes to the sheet");
        keys(&ctx, &mut app, &mut time, &[press(Key::ArrowRight, Modifiers::NONE)]);
        assert_eq!(app.doc().and_then(|d| d.selected), Some(0), "the first card");
        keys(&ctx, &mut app, &mut time, &[press(Key::ArrowRight, Modifiers::NONE)]);
        assert_eq!(app.doc().and_then(|d| d.selected), Some(1), "past the other copies of the first");
        keys(&ctx, &mut app, &mut time, &[press(Key::ArrowLeft, Modifiers::NONE)]);
        assert_eq!(app.doc().and_then(|d| d.selected), Some(0));
        keys(&ctx, &mut app, &mut time, &[press(Key::Enter, Modifiers::NONE)]);
        assert_eq!(app.doc().and_then(|d| d.selected), Some(0), "Enter keeps the card");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Ctrl+Alt+Plus and Ctrl+Alt+Minus make the text larger and smaller anywhere; Ctrl+Plus
    /// zooms a design's mat, and makes the text larger where there's no mat.
    #[test]
    fn text_size_keys() {
        let (ctx, mut app, mut time) = app();
        let zoom = |ctx: &egui::Context| (ctx.zoom_factor() * 10.0).round() / 10.0;
        keys(&ctx, &mut app, &mut time, &[press(Key::Plus, CTRL)]);
        assert_eq!(zoom(&ctx), 1.1, "Ctrl+Plus on Home");
        keys(&ctx, &mut app, &mut time, &[press(Key::Num0, CTRL)]);
        assert_eq!(zoom(&ctx), 1.0);
        keys(&ctx, &mut app, &mut time, &[press(Key::N, CTRL_SHIFT)]);
        let mat = |app: &App| app.doc().map_or(0.0, |d| d.view.zoom_percent());
        let before = mat(&app);
        keys(&ctx, &mut app, &mut time, &[press(Key::Plus, CTRL)]);
        assert_eq!(zoom(&ctx), 1.0, "Ctrl+Plus on a design zooms the mat, not the text");
        assert!(mat(&app) > before);
        let ctrl_alt = Modifiers { alt: true, ..CTRL };
        keys(&ctx, &mut app, &mut time, &[press(Key::Plus, ctrl_alt), press(Key::Equals, ctrl_alt)]);
        assert_eq!(zoom(&ctx), 1.2);
        keys(&ctx, &mut app, &mut time, &[press(Key::Minus, ctrl_alt)]);
        assert_eq!(zoom(&ctx), 1.1);
        keys(&ctx, &mut app, &mut time, &[press(Key::Num0, ctrl_alt)]);
        assert_eq!(zoom(&ctx), 1.0);
    }

    /// At one and a half times the size, with three tabs open, the top bar's buttons don't run
    /// into each other.
    #[test]
    fn the_top_bar_fits_with_large_text() {
        let dir = std::env::temp_dir().join(format!("mtgpp-zoom-{}", std::process::id()));
        let project = super::super::tests::demo_project(&dir);
        let ctx = egui::Context::default();
        ctx.set_zoom_factor(1.5);
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        app.new_project();
        app.new_project();
        app.active = 0;
        // A window 1400 by 1000 at 150%, in points.
        let size = vec2(1400.0, 1000.0) / 1.5;
        ctx.enable_accesskit();
        for mode in Mode::ALL {
            app.mode = mode;
            let mut controls = Vec::new();
            for _ in 0..4 {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| app.draw(ui));
                out.textures_delta.clear();
                if let Some(update) = &out.platform_output.accesskit_update {
                    let top = f64::from(super::super::TOP_BAR_H);
                    controls = update
                        .nodes
                        .iter()
                        .filter(|(_, n)| n.supports_action(egui::accesskit::Action::Focus))
                        .filter_map(|(_, n)| n.bounds())
                        .filter(|b| b.y1 <= top)
                        .collect();
                }
            }
            assert!(controls.len() >= 6, "{mode:?}: {controls:?}");
            for (i, a) in controls.iter().enumerate() {
                assert!(a.x1 <= f64::from(size.x), "{mode:?}: off the right edge: {a:?}");
                for b in controls.iter().skip(i + 1) {
                    let overlap = a.x0.max(b.x0) < a.x1.min(b.x1) - 1.0 && a.y0.max(b.y0) < a.y1.min(b.y1) - 1.0;
                    assert!(!overlap, "{mode:?}: {a:?} runs into {b:?}");
                }
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Tab brings what it goes to into view, down a design's rail and the panel on the right,
    /// with the text so large that neither fits the window.
    #[test]
    fn tab_scrolls_to_the_focus() {
        let ctx = egui::Context::default();
        ctx.set_zoom_factor(1.5);
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.pending.push("file.new_design".into());
        // A window 1280 by 800 at 150%, in points.
        let size = vec2(1280.0, 800.0) / 1.5;
        let mut time = 0.0;
        let mut step = |app: &mut App, events: Vec<Event>| {
            time += 0.05;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
        };
        step(&mut app, Vec::new());
        assert!(app.designing());
        let mut seen = 0;
        for _ in 0..80 {
            step(&mut app, vec![press(Key::Tab, Modifiers::NONE)]);
            // Long enough for the scroll to finish.
            for _ in 0..8 {
                step(&mut app, Vec::new());
            }
            let Some(r) = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)) else { continue };
            assert!(r.interact_rect.height() >= r.rect.height() - 1.0, "out of sight: {:?} of {:?} shows", r.interact_rect, r.rect);
            seen += 1;
        }
        assert!(seen > 40, "{seen}");
    }
}
