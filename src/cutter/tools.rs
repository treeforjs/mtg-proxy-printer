//! The tools a job uses, and what's in each tool holder: a cutting tool in one (the blade,
//! unless it's the Kraft or rotary blade or the punch tool; holder 1 unless set otherwise),
//! and a pen, a scoring stylus or the Heat Pen in the other. Whatever is in the other holder
//! does its part first, then the cutting tool cuts.

use serde::{Deserialize, Serialize};

/// What a stage of a job is done with, which decides how the cutter sets the tool up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    /// The AutoBlade, ratchet or deep-cut blade, as the Blade settings say.
    #[default]
    Blade,
    /// For chipboard, balsa and other thick materials.
    Kraft,
    /// For fabric: the cutter turns it to face the way it cuts.
    Rotary,
    /// For rhinestone templates.
    Punch,
    Pen,
    /// A scoring or embossing stylus: a rounded point that presses a crease.
    Stylus,
    /// Silhouette's Heat Pen, which presses foil on as it draws.
    HeatPen,
}

/// The codes the tool query answers with for blades (see `gpgl::tool_name`).
const BLADE_CODES: [u32; 5] = [1, 2, 3, 4, 5];
/// Every code the tool query has a name for, other than an empty holder.
const KNOWN_CODES: [u32; 6] = [1, 2, 3, 4, 5, 7];

impl ToolKind {
    /// What can go in the holder the cutting tool is in.
    pub const CUTTERS: [ToolKind; 4] = [ToolKind::Blade, ToolKind::Kraft, ToolKind::Rotary, ToolKind::Punch];
    /// What can go in the other holder.
    pub const OTHER: [ToolKind; 3] = [ToolKind::Pen, ToolKind::Stylus, ToolKind::HeatPen];

    pub fn label(self) -> &'static str {
        match self {
            ToolKind::Blade => "Blade",
            ToolKind::Kraft => "Kraft blade",
            ToolKind::Rotary => "Rotary blade",
            ToolKind::Punch => "Punch tool",
            ToolKind::Pen => "Pen",
            ToolKind::Stylus => "Scoring stylus",
            ToolKind::HeatPen => "Heat Pen",
        }
    }

    /// Its name in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            ToolKind::Blade => "blade",
            ToolKind::Kraft => "kraft blade",
            ToolKind::Rotary => "rotary blade",
            ToolKind::Punch => "punch tool",
            ToolKind::Pen => "pen",
            ToolKind::Stylus => "scoring stylus",
            ToolKind::HeatPen => "Heat Pen",
        }
    }

    /// A round point rather than a blade: set up as a pen is, with nothing to swivel and no
    /// corners to sharpen.
    pub fn is_point(self) -> bool {
        matches!(self, ToolKind::Pen | ToolKind::Stylus | ToolKind::HeatPen | ToolKind::Punch)
    }

    /// Whether it draws a line rather than cutting or pressing one.
    pub fn draws(self) -> bool {
        matches!(self, ToolKind::Pen | ToolKind::HeatPen)
    }

    /// Whether it can score a fold, with a light pass: a stylus, or a blade that isn't too
    /// heavy for it.
    pub fn scores(self) -> bool {
        matches!(self, ToolKind::Stylus | ToolKind::Blade)
    }

    /// How far its tip trails behind the holder, which the cutter allows for at corners: the
    /// blade's offset for a swivel blade; none for a point, nor for the rotary blade, which
    /// the cutter turns to face the way it cuts.
    pub fn offset(self, blade_offset_mm: f64) -> f64 {
        match self {
            ToolKind::Blade | ToolKind::Kraft => blade_offset_mm,
            _ => 0.0,
        }
    }

    /// Whether the AutoBlade's depth is set for it: only the AutoBlade's own, and only in
    /// holder 1, as inkscape-silhouette has it. The other blades are set by hand.
    pub fn has_depth(self) -> bool {
        self == ToolKind::Blade
    }

    /// The codes the cutter's tool query answers with when it's in a holder (see
    /// `gpgl::tool_name`). None are known for the scoring stylus, the punch tool or the
    /// Heat Pen.
    pub fn codes(self) -> &'static [u32] {
        match self {
            ToolKind::Blade => &[1, 2, 3],
            ToolKind::Kraft => &[4],
            ToolKind::Rotary => &[5],
            ToolKind::Pen => &[7],
            ToolKind::Stylus | ToolKind::Punch | ToolKind::HeatPen => &[],
        }
    }

    /// Whether the tool the cutter found in a holder (its code from the tool query) is plainly
    /// not this one. An empty holder or a tool it can't name could be anything (a pen in an
    /// adapter reads as empty), so it's only wrong when it's a tool it knows, of another kind;
    /// and for a tool with no code of its own, only when that's a blade, which would cut.
    pub fn is_wrong(self, code: u32) -> bool {
        if !KNOWN_CODES.contains(&code) {
            return false;
        }
        match self.codes() {
            [] => BLADE_CODES.contains(&code),
            codes => !codes.contains(&code),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    /// Folds are scored with a light pass of the blade, when there's no stylus: this force,
    /// 1–33…
    pub score_force: u32,
    /// …and this AutoBlade depth, shallow enough to crease the material without cutting it.
    pub score_depth: u32,
    /// A pen draws with this force, 1–33…
    pub pen_force: u32,
    /// …and this speed, 1–30.
    pub pen_speed: u32,
    /// What's in the holder the blade isn't in.
    pub other_holder: ToolKind,
    /// A scoring stylus presses with this force, 1–33…
    pub stylus_force: u32,
    /// …and this speed, 1–30.
    pub stylus_speed: u32,
    /// What's in the holder the Blade settings name: the blade, or another cutting tool.
    pub cutter: ToolKind,
    pub kraft_force: u32,
    pub kraft_speed: u32,
    pub rotary_force: u32,
    pub rotary_speed: u32,
    pub punch_force: u32,
    pub punch_speed: u32,
    pub heat_pen_force: u32,
    pub heat_pen_speed: u32,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            score_force: 10,
            score_depth: 1,
            // The pen's force and speed are inkscape-silhouette's for its Pen media
            // (`silhouette/Graphtec.py`, `MEDIA`, 113).
            pen_force: 18,
            pen_speed: 10,
            other_holder: ToolKind::Pen,
            // The rest are starting points to try on a spare piece: firm and slow for the
            // stylus, the punch and thick materials, slow for the Heat Pen so the foil has
            // time to take.
            stylus_force: 20,
            stylus_speed: 5,
            cutter: ToolKind::Blade,
            kraft_force: 33,
            kraft_speed: 3,
            rotary_force: 25,
            rotary_speed: 3,
            punch_force: 30,
            punch_speed: 3,
            heat_pen_force: 10,
            heat_pen_speed: 3,
        }
    }
}

/// How folds are scored, kept with the material: a light pass of the blade (its force and
/// AutoBlade depth), or the scoring stylus (its force and speed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folds {
    pub score_force: u32,
    pub score_depth: u32,
    pub stylus_force: u32,
    pub stylus_speed: u32,
}

impl Default for Folds {
    /// As every material starts: the tools' own starting points.
    fn default() -> Self {
        Tools::default().folds()
    }
}

impl Tools {
    /// How folds are scored.
    pub fn folds(&self) -> Folds {
        Folds { score_force: self.score_force, score_depth: self.score_depth, stylus_force: self.stylus_force, stylus_speed: self.stylus_speed }
    }

    /// Score folds as `f` says.
    pub fn set_folds(&mut self, f: Folds) {
        (self.score_force, self.score_depth, self.stylus_force, self.stylus_speed) = (f.score_force, f.score_depth, f.stylus_force, f.stylus_speed);
    }

    /// The force and speed a tool other than the blade works with; the blade's are the Blade
    /// settings.
    pub fn force_speed(&self, kind: ToolKind) -> Option<(u32, u32)> {
        match kind {
            ToolKind::Blade => None,
            ToolKind::Kraft => Some((self.kraft_force, self.kraft_speed)),
            ToolKind::Rotary => Some((self.rotary_force, self.rotary_speed)),
            ToolKind::Punch => Some((self.punch_force, self.punch_speed)),
            ToolKind::Pen => Some((self.pen_force, self.pen_speed)),
            ToolKind::Stylus => Some((self.stylus_force, self.stylus_speed)),
            ToolKind::HeatPen => Some((self.heat_pen_force, self.heat_pen_speed)),
        }
    }

    /// The same, to change.
    pub fn force_speed_mut(&mut self, kind: ToolKind) -> Option<(&mut u32, &mut u32)> {
        match kind {
            ToolKind::Blade => None,
            ToolKind::Kraft => Some((&mut self.kraft_force, &mut self.kraft_speed)),
            ToolKind::Rotary => Some((&mut self.rotary_force, &mut self.rotary_speed)),
            ToolKind::Punch => Some((&mut self.punch_force, &mut self.punch_speed)),
            ToolKind::Pen => Some((&mut self.pen_force, &mut self.pen_speed)),
            ToolKind::Stylus => Some((&mut self.stylus_force, &mut self.stylus_speed)),
            ToolKind::HeatPen => Some((&mut self.heat_pen_force, &mut self.heat_pen_speed)),
        }
    }
}

/// The cutting tool a code from the tool query names (see `gpgl::tool_name`): the blade for
/// the ratchet, AutoBlade and deep-cut blades, the Kraft blade, or the rotary blade. None for
/// anything else: an empty holder, the pen, or a tool it can't name.
pub fn cutting_tool(code: u32) -> Option<ToolKind> {
    ToolKind::CUTTERS.into_iter().find(|k| k.codes().contains(&code))
}

/// The settings to cut with `kind` in the holder the Blade settings name: the Blade settings
/// themselves for the blade; for another cutting tool, its own force and speed, with the
/// blade's offset only for a swivel blade and no AutoBlade depth.
pub fn cutting_settings(blade: &super::gpgl::CutSettings, kind: ToolKind) -> super::gpgl::CutSettings {
    match blade.tools.force_speed(kind) {
        Some((force, speed)) if kind != ToolKind::Blade => {
            super::gpgl::CutSettings { force, speed, autoblade: false, blade_offset_mm: kind.offset(blade.blade_offset_mm), ..blade.clone() }
        }
        _ => blade.clone(),
    }
}

/// What to say when a test cut was done with the cutting tool found in holder `holder`,
/// `kind`, rather than the one the Cut step names: which, and its settings from `blade`.
pub fn fitted(kind: ToolKind, blade: &super::gpgl::CutSettings, holder: u32) -> String {
    let s = cutting_settings(blade, kind);
    format!("Tool holder {holder} has the {} in it, so the test cut was cut with that, at force {} and speed {}.", kind.name(), s.force, s.speed)
}

/// The holder the blade isn't in.
pub fn other_holder(blade_holder: u32) -> u32 {
    if blade_holder == 2 { 1 } else { 2 }
}

/// What to put in each tool holder for the stages, to tell before they start: "Put the pen in
/// tool holder 2 and the blade in tool holder 1." Nothing when the blade does it all.
pub fn put_in(stages: &[super::Stage]) -> Option<String> {
    let mut holders: Vec<(u32, ToolKind)> = Vec::new();
    for s in stages {
        let h = (s.job.settings.tool_holder, s.tool);
        if !holders.contains(&h) {
            holders.push(h);
        }
    }
    if holders.iter().all(|(_, k)| *k == ToolKind::Blade) {
        return None;
    }
    let parts: Vec<String> = holders.iter().map(|(h, k)| format!("the {} in tool holder {h}", k.name())).collect();
    Some(format!("Put {}.", parts.join(" and ")))
}

/// Everything to tell before the stages start: what goes in each holder, and anything to do
/// to a tool first.
pub fn instructions(stages: &[super::Stage]) -> Vec<String> {
    let mut out: Vec<String> = put_in(stages).into_iter().collect();
    for s in stages {
        if let Some(note) = before_starting(s.tool).map(str::to_owned)
            && !out.contains(&note)
        {
            out.push(note);
        }
    }
    out
}

/// What there is to say about a tool before starting, if anything.
pub fn before_starting(kind: ToolKind) -> Option<&'static str> {
    // Neither inkscape-silhouette nor py_silhouette has a command for the Heat Pen's
    // temperature, so it's set as the pen's own instructions say.
    (kind == ToolKind::HeatPen)
        .then_some("MagicCraft can't set the Heat Pen's temperature: set it as the pen's instructions say, and let it heat up before you start.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_saved_before_there_were_tools_load_with_the_pen_in() {
        let t: Tools = serde_json::from_str(r#"{"score_force":12}"#).unwrap();
        assert_eq!(t, Tools { score_force: 12, ..Tools::default() });
        assert_eq!((t.other_holder, t.cutter), (ToolKind::Pen, ToolKind::Blade));
        let t = Tools { other_holder: ToolKind::HeatPen, cutter: ToolKind::Kraft, ..Tools::default() };
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains(r#""other_holder":"heat_pen""#) && json.contains(r#""cutter":"kraft""#), "{json}");
        assert_eq!(serde_json::from_str::<Tools>(&json).unwrap(), t);
        assert_eq!((other_holder(1), other_holder(2)), (2, 1));
    }

    #[test]
    fn each_kind_of_tool_is_set_up_its_own_way() {
        // No offset for a point or the rotary blade; the blade's for a swivel blade.
        assert_eq!(ToolKind::ALL_FOR_TESTS.map(|k| k.offset(0.9)), [0.9, 0.9, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(ToolKind::ALL_FOR_TESTS.map(ToolKind::has_depth), [true, false, false, false, false, false, false]);
        let t = Tools::default();
        assert_eq!(t.force_speed(ToolKind::Pen), Some((18, 10)));
        assert_eq!(t.force_speed(ToolKind::Blade), None, "the Blade settings'");
        for k in ToolKind::ALL_FOR_TESTS.into_iter().skip(1) {
            let (f, s) = t.force_speed(k).unwrap();
            assert!((1..=33).contains(&f) && (1..=30).contains(&s), "{k:?}");
        }
    }

    #[test]
    fn only_a_tool_the_cutter_knows_can_be_the_wrong_one() {
        // The AutoBlade where the pen should be would cut: wrong. An empty holder, or one
        // it can't name, could have a pen in an adapter.
        assert!(ToolKind::Pen.is_wrong(2));
        assert!(!ToolKind::Pen.is_wrong(7) && !ToolKind::Pen.is_wrong(0) && !ToolKind::Pen.is_wrong(255) && !ToolKind::Pen.is_wrong(6));
        assert!(ToolKind::Blade.is_wrong(7) && ToolKind::Blade.is_wrong(4));
        assert!(!ToolKind::Blade.is_wrong(1) && !ToolKind::Blade.is_wrong(2) && !ToolKind::Blade.is_wrong(3));
        assert!(ToolKind::Kraft.is_wrong(2) && !ToolKind::Kraft.is_wrong(4));
        assert!(ToolKind::Rotary.is_wrong(4) && !ToolKind::Rotary.is_wrong(5));
        // No code is known for these: only a blade in their place is wrong.
        for k in [ToolKind::Stylus, ToolKind::Punch, ToolKind::HeatPen] {
            assert!(k.is_wrong(2) && k.is_wrong(5), "{k:?}");
            assert!(!k.is_wrong(7) && !k.is_wrong(0), "{k:?}");
        }
        assert!(before_starting(ToolKind::HeatPen).is_some_and(|s| s.contains("temperature")));
        // What a test cut takes each code in a holder for.
        assert_eq!(
            [1, 2, 3, 4, 5, 7, 0, 255].map(cutting_tool),
            [Some(ToolKind::Blade), Some(ToolKind::Blade), Some(ToolKind::Blade), Some(ToolKind::Kraft), Some(ToolKind::Rotary), None, None, None]
        );
        assert_eq!(before_starting(ToolKind::Pen), None);
    }

    impl ToolKind {
        const ALL_FOR_TESTS: [ToolKind; 7] =
            [ToolKind::Blade, ToolKind::Kraft, ToolKind::Rotary, ToolKind::Punch, ToolKind::Pen, ToolKind::Stylus, ToolKind::HeatPen];
    }
}
