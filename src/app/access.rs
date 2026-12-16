//! What a screen reader (Orca, through AccessKit) is told about the controls the app draws
//! itself: each one's role and name. egui's own widgets describe themselves.
//!
//! The tree is only built while a screen reader asks for it, so none of this costs anything
//! otherwise.

use egui::accesskit::Role;
use egui::{Response, Ui, WidgetInfo, WidgetType};

/// A control drawn by hand that acts as a button.
pub(super) fn button(resp: &Response, name: &str) {
    let enabled = resp.enabled();
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
}

/// One of a list to pick from, such as a card or a layer, and whether it's the one picked.
pub(super) fn choice(resp: &Response, selected: bool, name: &str) {
    let enabled = resp.enabled();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, enabled, selected, name));
}

/// A box drawn by hand that's ticked or not.
pub(super) fn checkbox(resp: &Response, ticked: bool, name: &str) {
    let enabled = resp.enabled();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, ticked, name));
}

/// A name for a control with no label of its own beside it, such as a text box whose
/// heading says what goes in it.
pub(super) fn name(resp: &Response, name: &str) {
    resp.ctx.accesskit_node_builder(resp.id, |node| node.set_label(name));
}

/// A name for whatever has the keyboard focus, for a control drawn by craft-ui that has
/// none of its own, such as the command palette's search field.
pub(super) fn focused(ctx: &egui::Context, name: &str) {
    if let Some(id) = ctx.memory(|m| m.focused()) {
        ctx.accesskit_node_builder(id, |node| node.set_label(name));
    }
}

/// Text painted rather than laid out as a label, so it's read like one.
pub(super) fn text(resp: &Response, text: &str) {
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
}

/// An area worked on with the pointer and the keys, such as the sheet of cards or a
/// design's mat, described in words: what's on it and what's selected. `name` is only
/// called while a screen reader is listening.
pub(super) fn canvas(resp: &Response, name: impl FnOnce() -> String) {
    resp.ctx.accesskit_node_builder(resp.id, |node| {
        node.set_role(Role::Canvas);
        node.set_label(name());
    });
}

/// A row with a label painted on its left: the label is read as text, and the row is a
/// group named by it, so the control in it is announced with its label.
pub(super) fn labelled_row(ui: &Ui, label: &Response, name: &str) {
    text(label, name);
    let label = label.id.accesskit_id();
    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
        node.set_role(Role::Group);
        node.push_labelled_by(label);
    });
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::HashMap;

    use egui::accesskit::{Action, Node, NodeId, Role, TreeUpdate};

    use super::super::App;
    use super::super::commands::Mode;

    /// The controls a screen reader can move to (they take the keyboard focus) that have no
    /// name: not their own, not from a label, and not from a labelled group they're in.
    /// Each is described by its role, value and place.
    pub fn unnamed(update: &TreeUpdate) -> Vec<String> {
        let nodes: HashMap<NodeId, &Node> = update.nodes.iter().map(|(id, n)| (*id, n)).collect();
        let mut parent: HashMap<NodeId, NodeId> = HashMap::new();
        for (id, n) in &update.nodes {
            for c in n.children() {
                parent.insert(*c, *id);
            }
        }
        let named = |n: &Node| n.label().is_some_and(|l| !l.trim().is_empty()) || !n.labelled_by().is_empty();
        let in_named_group = |id: NodeId| {
            let mut at = parent.get(&id);
            for _ in 0..6 {
                let Some(p) = at else { return false };
                if nodes.get(p).is_some_and(|n| n.role() == Role::Group && named(n)) {
                    return true;
                }
                at = parent.get(p);
            }
            false
        };
        update
            .nodes
            .iter()
            .filter(|(_, n)| n.supports_action(Action::Focus))
            .filter(|(id, n)| !(named(n) || in_named_group(*id)))
            .map(|(_, n)| format!("{:?} {:?} at {:?}", n.role(), n.value(), n.bounds().map(|b| (b.x0.round(), b.y0.round()))))
            .collect()
    }

    /// Draw the app a few times with the screen reader tree on, and return what's unnamed.
    pub fn unnamed_after(ctx: &egui::Context, app: &mut App, commands: &[&str]) -> Vec<String> {
        for c in commands {
            app.pending.push((*c).into());
        }
        let mut found = Vec::new();
        for _ in 0..3 {
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            if let Some(update) = &out.platform_output.accesskit_update {
                found = unnamed(update);
            }
        }
        found
    }

    /// Every control a screen reader can reach says what it is, in each step of a project
    /// and of a design, on Home, and in the dialogs.
    #[test]
    fn every_control_has_a_name() {
        let dir = std::env::temp_dir().join(format!("mtgpp-access-{}", std::process::id()));
        let project = super::super::tests::demo_project(&dir);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        // A cut done, for Home, the Cut panel and the Cut history to show.
        app.log_cut(1, "the design");
        app.log_end(1, true, None);
        let mut views: Vec<(String, Vec<String>)> = Vec::new();
        let mut check = |app: &mut App, what: &str, commands: &[&str]| {
            let found = unnamed_after(&ctx, app, commands);
            app.settings_changed_at = None;
            if !found.is_empty() {
                views.push((what.to_owned(), found));
            }
        };
        check(&mut app, "home", &["app.home"]);
        for mode in Mode::ALL {
            if let Some(d) = app.docs.get_mut(app.active) {
                d.selected = Some(0);
            }
            check(&mut app, mode.label(), &[mode.command()]);
        }
        for dialog in ["cards.add_deck", "cards.export_list", "app.settings", "help.workflow", "cards.make_card", "cut.history", "cards.offline"] {
            check(&mut app, dialog, &["mode.cards", dialog]);
            app.add_dialog = None;
            app.export_open = false;
            app.settings_open = false;
            app.help_open = false;
            app.make_card = None;
            app.log.open = false;
            app.offline = None;
        }
        // The walkthrough, at steps with tables, code, buttons and what the app sees.
        for step in ["about", "install", "connect", "test-cut", "card-stock", "printer", "backs"] {
            app.walk.go_to(step, 0.0);
            check(&mut app, &format!("the walkthrough at {step}"), &["help.walkthrough"]);
        }
        app.close_walk();
        check(&mut app, "a design", &["file.new_design", "design.add_square", "design.add_text"]);
        check(&mut app, "making one for each line", &["design.from_list"]);
        check(&mut app, "a design's layers", &["edit.select_all"]);
        check(&mut app, "templates", &["design.templates"]);
        check(&mut app, "the shape library", &["design.shapes"]);
        check(&mut app, "printing a design", &["edit.select_all", "design.toggle_print", "mode.print"]);
        check(&mut app, "a design's cut", &["mode.cut"]);
        check(&mut app, "exporting a design", &["mode.cards", "file.export_design"]);
        app.palette.open();
        check(&mut app, "the palette", &["mode.cards"]);
        let _ = std::fs::remove_dir_all(dir);
        assert!(views.is_empty(), "{views:#?}");
    }
}
