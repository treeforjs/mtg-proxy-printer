//! What you cut, and how: a library of materials, each with its blade settings, and your own
//! materials beside them. Choosing a material fills in the blade settings; a paper you print
//! cards on can be linked to one, so choosing the paper chooses how it's cut.
//!
//! The built-in settings are starting points, to try on a spare piece before a real cut.

use serde::{Deserialize, Serialize};

use crate::cutter::gpgl::{CutSettings, Kiss};
use crate::cutter::tools::{Folds, ToolKind};

/// The blade a material is cut with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    /// Sets its own depth: the cutter turns it to the depth asked for.
    #[default]
    AutoBlade,
    /// Set to its depth by hand, with the cap.
    Ratchet,
    /// For thick card, chipboard and thin cardboard; set to its depth by hand.
    Kraft,
    /// Rolls through fabric and felt with no backing; it has no depth to set.
    Rotary,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::AutoBlade, Tool::Ratchet, Tool::Kraft, Tool::Rotary];

    pub fn label(self) -> &'static str {
        match self {
            Tool::AutoBlade => "AutoBlade",
            Tool::Ratchet => "Ratchet blade",
            Tool::Kraft => "Kraft blade",
            Tool::Rotary => "Rotary blade",
        }
    }

    /// The tool holder it goes in on a Cameo 4 or 5: the Kraft and rotary blades only fit
    /// the second.
    pub fn holder(self) -> u32 {
        match self {
            Tool::AutoBlade | Tool::Ratchet => 1,
            Tool::Kraft | Tool::Rotary => 2,
        }
    }

    /// Whether it has a depth: the AutoBlade's is set by the cutter, the others' by hand.
    pub fn has_depth(self) -> bool {
        self != Tool::Rotary
    }

    /// What the job cuts with (see [`crate::cutter::tools`]): the AutoBlade and the ratchet
    /// blade are both the blade.
    pub fn kind(self) -> ToolKind {
        match self {
            Tool::AutoBlade | Tool::Ratchet => ToolKind::Blade,
            Tool::Kraft => ToolKind::Kraft,
            Tool::Rotary => ToolKind::Rotary,
        }
    }
}

/// A material and the settings it's cut with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    /// Never changes, so designs and papers can name it: "card-stock" for a built-in one,
    /// "own-1" for one of your own.
    pub id: String,
    pub name: String,
    pub tool: Tool,
    pub holder: u32,
    /// The blade's depth, 0–10.
    pub depth: u32,
    /// 1–33.
    pub force: u32,
    /// 1–30.
    pub speed: u32,
    /// How many times each outline is cut.
    pub passes: u32,
    /// How it's kiss-cut, through the top layer but not the backing, when that isn't how it
    /// starts: a built-in material's kiss cut starts as its blade settings do, one of your own
    /// as sticker paper's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kiss: Option<Kiss>,
    /// How folds are scored in it, when that isn't how every material starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folds: Option<Folds>,
}

impl Default for Material {
    fn default() -> Self {
        let s = CutSettings::default();
        Self {
            id: String::new(),
            name: String::new(),
            tool: Tool::AutoBlade,
            holder: 1,
            depth: s.depth,
            force: s.force,
            speed: s.speed,
            passes: s.passes,
            kiss: None,
            folds: None,
        }
    }
}

const fn starting(id: &'static str, name: &'static str, tool: Tool, depth: u32, force: u32, speed: u32, passes: u32) -> Starting {
    Starting { id, name, tool, depth, force, speed, passes }
}

/// A built-in material as it comes.
struct Starting {
    id: &'static str,
    name: &'static str,
    tool: Tool,
    depth: u32,
    force: u32,
    speed: u32,
    passes: u32,
}

/// The built-in materials: the usual papers, card stocks, vinyls and fabrics. Their settings
/// are where to start, gathered from the cutter's own material list and from trying; cut a
/// small shape on a spare piece first, and change them to suit your blade and your stock.
const BUILT_IN: &[Starting] = &[
    starting("copy-paper", "Copy paper (20 lb, 75 gsm)", Tool::AutoBlade, 2, 10, 8, 1),
    starting("card-stock-light", "Card stock, light (50–65 lb)", Tool::AutoBlade, 5, 22, 8, 1),
    // The same as the blade settings the app has always started with.
    starting("card-stock", "Card stock (65–80 lb)", Tool::AutoBlade, 7, 30, 10, 2),
    starting("card-stock-heavy", "Card stock, heavy (100–110 lb)", Tool::AutoBlade, 9, 33, 5, 2),
    starting("card-stock-textured", "Textured card stock", Tool::AutoBlade, 8, 32, 6, 2),
    starting("card-stock-glitter", "Glitter card stock", Tool::AutoBlade, 10, 33, 3, 2),
    starting("card-stock-foil", "Foil card stock", Tool::AutoBlade, 6, 24, 5, 2),
    // A film on top is tough for its thickness: deeper, harder and slower than the card alone.
    starting("card-stock-laminated", "Card stock, laminated", Tool::AutoBlade, 8, 33, 5, 2),
    starting("photo-paper", "Photo paper", Tool::AutoBlade, 4, 20, 5, 1),
    starting("vellum", "Vellum", Tool::AutoBlade, 2, 12, 5, 1),
    starting("kraft-board", "Kraft board", Tool::AutoBlade, 9, 33, 5, 2),
    starting("chipboard", "Chipboard (1 mm)", Tool::Kraft, 6, 33, 3, 4),
    starting("cardboard", "Thin cardboard", Tool::Kraft, 10, 33, 2, 5),
    starting("vinyl", "Adhesive vinyl", Tool::AutoBlade, 1, 8, 8, 1),
    starting("iron-on", "Iron-on (heat-transfer) vinyl", Tool::AutoBlade, 1, 6, 8, 1),
    starting("sticker-paper", "Sticker paper", Tool::AutoBlade, 3, 14, 8, 1),
    starting("printable-vinyl", "Printable vinyl", Tool::AutoBlade, 2, 10, 8, 1),
    starting("washi-sheet", "Washi sheet", Tool::AutoBlade, 1, 6, 5, 1),
    starting("fabric-bonded", "Fabric, bonded", Tool::AutoBlade, 3, 20, 3, 1),
    starting("felt", "Felt", Tool::Rotary, 0, 20, 3, 1),
    // Thinner than felt, so a little lighter.
    starting("fabric-cotton", "Cotton fabric (quilting)", Tool::Rotary, 0, 18, 3, 1),
];

impl Starting {
    fn material(&self) -> Material {
        Material {
            id: self.id.to_owned(),
            name: self.name.to_owned(),
            tool: self.tool,
            holder: self.tool.holder(),
            depth: self.depth,
            force: self.force,
            speed: self.speed,
            passes: self.passes,
            kiss: None,
            folds: None,
        }
    }
}

/// A word of advice for some built-in materials, beside their settings.
pub fn tip(id: &str) -> Option<&'static str> {
    Some(match id {
        "iron-on" => "Shiny side down on the mat, and the design flipped across, so it reads the right way once ironed on.",
        "sticker-paper" | "printable-vinyl" => {
            "Kiss cuts go through the top layer only, leaving the backing whole: try them with Test kiss cut. Cutting right through, \
             backing and all, takes the blade settings, which start the same: raise them until a test cut goes through."
        }
        "vinyl" => "Cut through the top layer only, leaving the backing whole.",
        "card-stock-glitter" | "card-stock-foil" => "Glitter or foil side up.",
        "card-stock-laminated" => "Card stock with a laminate or sticker paper on top, film side up. A sharp blade cuts the film cleanly.",
        "chipboard" | "cardboard" => "Tape it to the mat, and slow down: it takes several passes.",
        "felt" | "fabric-bonded" => "Use a strong-grip mat.",
        "fabric-cotton" => "Pressed, and smoothed onto a strong-grip mat with its selvage (the lengthwise grain) running up and down the mat.",
        _ => return None,
    })
}

/// Whether a material is usually kiss-cut: printed on and cut into stickers.
pub fn kiss_cut(id: &str) -> bool {
    matches!(id, "sticker-paper" | "printable-vinyl")
}

/// Whether `id` is a built-in material.
pub fn is_built_in(id: &str) -> bool {
    BUILT_IN.iter().any(|b| b.id == id)
}

/// A built-in material as it comes, before any changes.
pub fn starting_settings(id: &str) -> Option<Material> {
    BUILT_IN.iter().find(|b| b.id == id).map(Starting::material)
}

/// Every material: the built-in ones (with your changes to them) in their order, then your
/// own, A to Z. `own` holds your materials and your changes to built-in ones.
pub fn library(own: &[Material]) -> Vec<Material> {
    let mut out: Vec<Material> = BUILT_IN.iter().map(|b| own.iter().find(|m| m.id == b.id).cloned().unwrap_or_else(|| b.material())).collect();
    let mut mine: Vec<Material> = own.iter().filter(|m| !is_built_in(&m.id)).cloned().collect();
    mine.sort_by_key(|m| m.name.to_lowercase());
    out.extend(mine);
    out
}

/// The material called `id`, with your changes.
pub fn find(own: &[Material], id: &str) -> Option<Material> {
    own.iter().find(|m| m.id == id).cloned().or_else(|| starting_settings(id))
}

/// A material by its id or name (any case), as the command line takes it.
pub fn lookup(own: &[Material], name: &str) -> Option<Material> {
    let name = name.trim();
    library(own).into_iter().find(|m| m.id == name || m.name.eq_ignore_ascii_case(name))
}

/// Whether a built-in material has been changed from how it comes.
pub fn changed(own: &[Material], id: &str) -> bool {
    is_built_in(id) && own.iter().any(|m| m.id == id)
}

/// Keep a material: one of your own, or a change to a built-in one. A built-in one changed
/// back to how it comes is no longer kept as a change.
pub fn save(own: &mut Vec<Material>, m: Material) {
    if starting_settings(&m.id).is_some_and(|s| s == m) {
        own.retain(|o| o.id != m.id);
        return;
    }
    match own.iter_mut().find(|o| o.id == m.id) {
        Some(o) => *o = m,
        None => own.push(m),
    }
}

/// Forget one of your materials, or your changes to a built-in one.
pub fn remove(own: &mut Vec<Material>, id: &str) {
    own.retain(|m| m.id != id);
}

/// A new material of your own, cut with `settings`, under a name no other material has.
pub fn new_own(own: &[Material], settings: &CutSettings) -> Material {
    let n = (1..).find(|n| !own.iter().any(|m| m.id == format!("own-{n}"))).unwrap_or(1);
    let names: Vec<String> = library(own).into_iter().map(|m| m.name.to_lowercase()).collect();
    let name = std::iter::once("My material".to_owned())
        .chain((2..).map(|i| format!("My material {i}")))
        .find(|n| !names.contains(&n.to_lowercase()))
        .unwrap_or_default();
    let mut m = Material { id: format!("own-{n}"), name, ..Material::default() };
    m.take_from(settings);
    m
}

impl Material {
    /// Fill in the blade settings from the material. Everything else (the blade offset, the
    /// calibration, the mat) stays as it is.
    pub fn apply_to(&self, s: &mut CutSettings) {
        s.autoblade = self.tool == Tool::AutoBlade;
        s.tool_holder = self.holder.clamp(1, 2);
        s.depth = self.depth.min(10);
        s.force = self.force.clamp(1, 33);
        s.speed = self.speed.clamp(1, 30);
        s.passes = self.passes.clamp(1, 5);
        // The Kraft and rotary blades cut with their own force and speed: the material's.
        s.tools.cutter = self.tool.kind();
        if let Some((force, speed)) = s.tools.force_speed_mut(self.tool.kind()) {
            (*force, *speed) = (s.force, s.speed);
        }
        let f = self.folds.unwrap_or_default();
        s.tools.set_folds(Folds {
            score_force: f.score_force.clamp(1, 33),
            score_depth: f.score_depth.min(10),
            stylus_force: f.stylus_force.clamp(1, 33),
            stylus_speed: f.stylus_speed.clamp(1, 30),
        });
        let k = self.kiss();
        s.kiss = Kiss { force: k.force.clamp(1, 33), speed: k.speed.clamp(1, 30), depth: k.depth.min(10), passes: k.passes.clamp(1, 5) };
    }

    /// Take the blade settings into the material, as they've been changed.
    pub fn take_from(&mut self, s: &CutSettings) {
        self.tool = match (s.tools.cutter, s.autoblade, self.tool) {
            (ToolKind::Kraft, ..) => Tool::Kraft,
            (ToolKind::Rotary, ..) => Tool::Rotary,
            (_, true, _) => Tool::AutoBlade,
            (ToolKind::Blade, false, Tool::Kraft | Tool::Rotary) | (_, false, Tool::AutoBlade) => Tool::Ratchet,
            (_, false, t) => t,
        };
        self.holder = s.tool_holder;
        let (force, speed) = s.tools.force_speed(self.tool.kind()).unwrap_or((s.force, s.speed));
        (self.depth, self.force, self.speed, self.passes) = (s.depth, force, speed, s.passes);
        self.kiss = Some(s.kiss).filter(|k| *k != self.starting_kiss());
        self.folds = Some(s.tools.folds()).filter(|f| *f != Folds::default());
    }

    /// How it's kiss-cut: through the top layer, not the backing.
    pub fn kiss(&self) -> Kiss {
        self.kiss.unwrap_or_else(|| self.starting_kiss())
    }

    /// The kiss cut as the material starts: a built-in one's blade settings as they come (sticker
    /// paper's are a kiss cut), or sticker paper's for one of your own.
    fn starting_kiss(&self) -> Kiss {
        starting_settings(&self.id).map_or_else(Kiss::default, |s| Kiss { force: s.force, speed: s.speed, depth: s.depth, passes: s.passes })
    }

    /// Whether the blade settings are the material's.
    pub fn matches(&self, s: &CutSettings) -> bool {
        let mut m = self.clone();
        m.take_from(s);
        m == *self
    }

    /// "AutoBlade depth 7, force 30, speed 10, 2 passes".
    pub fn summary(&self) -> String {
        let depth = match self.tool {
            Tool::Rotary => String::new(),
            _ => format!(" depth {}", self.depth),
        };
        let holder = if self.holder == self.tool.holder() { String::new() } else { format!(" in holder {}", self.holder) };
        let passes = |n: u32| if n == 1 { "1 pass".to_owned() } else { format!("{n} passes") };
        let kiss = match self.kiss {
            Some(k) => format!("; kiss cut depth {}, force {}, speed {}, {}", k.depth, k.force, k.speed, passes(k.passes)),
            None => String::new(),
        };
        let folds = match self.folds {
            Some(f) => format!(
                "; folds scored at force {}, depth {} (stylus force {}, speed {})",
                f.score_force, f.score_depth, f.stylus_force, f.stylus_speed
            ),
            None => String::new(),
        };
        format!("{}{depth}{holder}, force {}, speed {}, {}{kiss}{folds}", self.tool.label(), self.force, self.speed, passes(self.passes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_has_the_usual_materials_with_sensible_settings() {
        let all = library(&[]);
        for name in [
            "Copy paper",
            "Card stock, light",
            "Card stock, heavy",
            "Textured card stock",
            "Glitter card stock",
            "Foil card stock",
            "Card stock, laminated",
            "Kraft board",
            "Chipboard",
            "Adhesive vinyl",
            "Iron-on (heat-transfer) vinyl",
            "Sticker paper",
            "Printable vinyl",
            "Felt",
            "Fabric, bonded",
            "Cotton fabric",
            "Washi sheet",
            "Thin cardboard",
        ] {
            assert!(all.iter().any(|m| m.name.starts_with(name)), "{name}");
        }
        for (i, m) in all.iter().enumerate() {
            assert!(all.iter().skip(i + 1).all(|o| o.id != m.id && o.name != m.name), "{} is there twice", m.id);
            assert!((1..=33).contains(&m.force) && (1..=30).contains(&m.speed) && m.depth <= 10 && (1..=5).contains(&m.passes), "{m:?}");
            assert_eq!(m.holder, m.tool.holder());
        }
        // Card stock cuts as the app always has.
        let card = find(&[], "card-stock").unwrap();
        let mut s = CutSettings { force: 1, depth: 1, ..CutSettings::default() };
        card.apply_to(&mut s);
        assert_eq!(s, CutSettings { kiss: card.kiss(), ..CutSettings::default() });
    }

    #[test]
    fn kiss_cuts_are_kept_with_the_material_and_start_as_it_does() {
        // Sticker paper's kiss cut starts as its blade settings do: the one set of numbers
        // there is, which is also the kiss cut with no material.
        let sticker = find(&[], "sticker-paper").unwrap();
        assert_eq!(sticker.kiss(), Kiss { force: sticker.force, speed: sticker.speed, depth: sticker.depth, passes: sticker.passes });
        assert_eq!(sticker.kiss(), Kiss::default());
        assert!(!serde_json::to_string(&sticker).unwrap().contains("kiss"), "left out until it's changed");
        let mut own = Vec::new();
        let mut s = CutSettings::default();
        sticker.apply_to(&mut s);
        assert_eq!((s.kissing().force, s.kissing().depth, s.kissing().tool_holder), (14, 3, 1));
        // Changed by hand, it's kept with the material, apart from the blade settings.
        (s.kiss.force, s.force) = (11, 25);
        let mut m = sticker.clone();
        m.take_from(&s);
        save(&mut own, m);
        assert!(changed(&own, "sticker-paper"));
        let kept = find(&own, "sticker-paper").unwrap();
        assert_eq!((kept.kiss().force, kept.kiss().depth, kept.force), (11, 3, 25));
        assert!(kept.summary().ends_with("; kiss cut depth 3, force 11, speed 8, 1 pass"), "{}", kept.summary());
        // Another material has its own, and going back brings this one's back.
        find(&own, "printable-vinyl").unwrap().apply_to(&mut s);
        assert_eq!((s.kiss.force, s.kiss.depth), (10, 2));
        kept.apply_to(&mut s);
        assert_eq!(s.kiss.force, 11);
        // Changed back, it's as it comes again.
        (s.kiss.force, s.force) = (14, 14);
        let mut m = kept.clone();
        m.take_from(&s);
        save(&mut own, m);
        assert!(own.is_empty());
        // A material of your own takes the kiss cut in use.
        s.kiss.depth = 2;
        assert_eq!(new_own(&own, &s).kiss().depth, 2);
        assert!(kiss_cut("sticker-paper") && !kiss_cut("card-stock"));
    }

    #[test]
    fn folds_are_kept_with_the_material() {
        // Light and heavy card stock start alike, and each keeps its own once changed.
        let mut own = Vec::new();
        let (light, heavy) = (find(&own, "card-stock-light").unwrap(), find(&own, "card-stock-heavy").unwrap());
        let mut s = CutSettings::default();
        light.apply_to(&mut s);
        assert_eq!(s.tools.folds(), Folds::default());
        assert!(!serde_json::to_string(&light).unwrap().contains("folds"), "left out until it's changed");
        (s.tools.score_force, s.tools.score_depth) = (8, 1);
        let mut m = light.clone();
        m.take_from(&s);
        save(&mut own, m);
        heavy.apply_to(&mut s);
        assert_eq!(s.tools.score_force, Folds::default().score_force, "heavy card stock's own");
        (s.tools.score_force, s.tools.score_depth, s.tools.stylus_force) = (16, 2, 26);
        let mut m = heavy.clone();
        m.take_from(&s);
        save(&mut own, m);
        find(&own, "card-stock-light").unwrap().apply_to(&mut s);
        assert_eq!((s.tools.score_force, s.tools.stylus_force), (8, Folds::default().stylus_force));
        let kept = find(&own, "card-stock-heavy").unwrap();
        kept.apply_to(&mut s);
        assert_eq!((s.tools.score_force, s.tools.score_depth, s.tools.stylus_force), (16, 2, 26));
        assert!(kept.summary().ends_with("; folds scored at force 16, depth 2 (stylus force 26, speed 5)"), "{}", kept.summary());
        // The pen isn't the material's: it stays as it is.
        s.tools.pen_force = 21;
        light.apply_to(&mut s);
        assert_eq!(s.tools.pen_force, 21);
        // Changed back, it's as it comes again.
        kept.apply_to(&mut s);
        s.tools.set_folds(Folds::default());
        let mut m = kept.clone();
        m.take_from(&s);
        save(&mut own, m);
        assert!(!changed(&own, "card-stock-heavy"));
    }

    #[test]
    fn choosing_a_material_fills_in_the_blade_and_nothing_else() {
        let textured = find(&[], "card-stock-textured").unwrap();
        let mut s = CutSettings { offset_x_mm: 1.5, overcut_mm: 2.0, mat: crate::cutter::gpgl::Mat::Mat12x24, ..CutSettings::default() };
        textured.apply_to(&mut s);
        assert_eq!((s.depth, s.force, s.speed, s.passes), (8, 32, 6, 2));
        assert!(s.autoblade && s.tool_holder == 1);
        assert_eq!((s.offset_x_mm, s.overcut_mm, s.mat), (1.5, 2.0, crate::cutter::gpgl::Mat::Mat12x24));
        assert!(textured.matches(&s));
        // A Kraft blade is set by hand, in the second holder: no AutoBlade depth is sent.
        find(&[], "chipboard").unwrap().apply_to(&mut s);
        assert!(!s.autoblade && s.tool_holder == 2);
        let commands = crate::cutter::gpgl::tool_commands(&crate::cutter::gpgl::MODELS[0], &s);
        assert!(commands.contains(&"J2".to_owned()) && !commands.iter().any(|c| c.starts_with("TF")), "{commands:?}");
    }

    #[test]
    fn changes_to_built_in_materials_are_kept_and_can_be_undone() {
        let mut own = Vec::new();
        let mut vinyl = find(&own, "vinyl").unwrap();
        vinyl.force = 10;
        save(&mut own, vinyl.clone());
        assert!(changed(&own, "vinyl"));
        assert_eq!(find(&own, "vinyl").unwrap().force, 10);
        assert_eq!(library(&own).iter().filter(|m| m.id == "vinyl").count(), 1, "still listed once, in its place");
        // Changed back by hand, it's no longer a change.
        vinyl.force = starting_settings("vinyl").unwrap().force;
        save(&mut own, vinyl);
        assert!(own.is_empty() && !changed(&own, "vinyl"));
    }

    #[test]
    fn own_materials_are_added_named_edited_and_removed() {
        let mut own = Vec::new();
        let s = CutSettings { force: 12, depth: 3, autoblade: false, tool_holder: 2, ..CutSettings::default() };
        let mut m = new_own(&own, &s);
        assert_eq!((m.id.as_str(), m.name.as_str()), ("own-1", "My material"));
        assert_eq!((m.tool, m.holder, m.force, m.depth), (Tool::Ratchet, 2, 12, 3));
        save(&mut own, m.clone());
        let second = new_own(&own, &s);
        assert_eq!((second.id.as_str(), second.name.as_str()), ("own-2", "My material 2"));
        m.name = "Shimmer vinyl".into();
        m.tool = Tool::Kraft;
        save(&mut own, m.clone());
        assert_eq!(lookup(&own, "shimmer VINYL").map(|m| m.id), Some("own-1".to_owned()));
        assert_eq!(library(&own).last().map(|m| m.name.as_str()), Some("Shimmer vinyl"));
        // Turning the AutoBlade on makes it an AutoBlade material.
        m.take_from(&CutSettings { autoblade: true, tool_holder: 1, ..CutSettings::default() });
        assert_eq!(m.tool, Tool::AutoBlade);
        remove(&mut own, "own-1");
        assert!(find(&own, "own-1").is_none());
        // Removing a change to a built-in material leaves the material as it comes.
        assert_eq!(find(&own, "felt"), starting_settings("felt"));
    }

    #[test]
    fn a_kraft_material_cuts_with_the_kraft_blade() {
        let chipboard = find(&[], "chipboard").unwrap();
        let mut s = CutSettings::default();
        chipboard.apply_to(&mut s);
        assert_eq!((s.tools.cutter, s.tool_holder), (ToolKind::Kraft, 2));
        assert_eq!(s.tools.force_speed(ToolKind::Kraft), Some((chipboard.force, chipboard.speed)), "its own force and speed");
        assert!(chipboard.matches(&s));
        let stages = crate::design::cut::stages(
            vec![(
                crate::design::cut::Step::Cut,
                vec![crate::design::cut::Piece {
                    poly: crate::design::geom::Poly::open(vec![(0.0, 0.0), (10.0, 0.0)]),
                    shape: 1,
                    op: crate::design::Op::Cut,
                }],
            )],
            &s,
        )
        .unwrap();
        assert_eq!(stages.first().map(|s| (s.tool, s.job.settings.force)), Some((ToolKind::Kraft, chipboard.force)));
        // Its test cut too, in holder 2, with no AutoBlade depth.
        let l = crate::layout::compute_layout(&crate::layout::LayoutSettings::default()).unwrap();
        let test = crate::cutter::test_cut(crate::project::test_cut_job(&l, &s), &s);
        assert_eq!(
            (test.tool, test.job.settings.tool_holder, test.job.settings.force, test.job.settings.autoblade),
            (ToolKind::Kraft, 2, chipboard.force, false)
        );
        let mut t = crate::cutter::DryRunTransport::for_stages(std::slice::from_ref(&test));
        crate::cutter::run_stages(&mut t, std::slice::from_ref(&test), &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        // Back to card stock: the blade again.
        find(&[], "card-stock").unwrap().apply_to(&mut s);
        assert_eq!(s.tools.cutter, ToolKind::Blade);
    }

    #[test]
    fn materials_round_trip_through_the_settings() {
        let mut settings = crate::settings::Settings::default();
        let mut m = new_own(&settings.materials, &CutSettings::default());
        m.tool = Tool::Rotary;
        m.holder = 2;
        save(&mut settings.materials, m.clone());
        let mut felt = find(&[], "felt").unwrap();
        felt.speed = 2;
        save(&mut settings.materials, felt.clone());
        settings.cut_material = Some(m.id.clone());
        settings.print.paper.material = Some("card-stock-textured".into());
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains(r#""tool":"rotary""#), "{json}");
        let back: crate::settings::Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, settings);
        assert_eq!(find(&back.materials, "felt"), Some(felt));
        assert_eq!(find(&back.materials, &m.id), Some(m));
        // Settings saved before materials load with none of them.
        let old: crate::settings::Settings = serde_json::from_str(r#"{"cut":{"force":12},"print":{"paper":{"name":"Glossy"}}}"#).unwrap();
        assert!(old.materials.is_empty() && old.cut_material.is_none() && old.print.paper.material.is_none());
        // And unchanged settings save as they did.
        let plain = serde_json::to_string(&crate::settings::Settings::default()).unwrap();
        assert!(!plain.contains("material") && !plain.contains("kiss"), "{plain}");
    }

    #[test]
    fn summaries_say_how_a_material_is_cut() {
        assert_eq!(find(&[], "card-stock").unwrap().summary(), "AutoBlade depth 7, force 30, speed 10, 2 passes");
        assert_eq!(find(&[], "felt").unwrap().summary(), "Rotary blade, force 20, speed 3, 1 pass");
        let odd = Material { holder: 2, ..find(&[], "vinyl").unwrap() };
        assert!(odd.summary().starts_with("AutoBlade depth 1 in holder 2,"));
        assert!(tip("iron-on").is_some() && tip("copy-paper").is_none());
    }
}
