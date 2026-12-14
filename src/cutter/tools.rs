//! The tools a job uses besides the blade, and what's in each tool holder: the blade in one
//! (holder 1 unless set otherwise), and a pen or a scoring stylus in the other. Whatever is
//! in the other holder does its part first, then the blade cuts.

use serde::{Deserialize, Serialize};

/// What a stage of a job is done with, which decides how the cutter sets the tool up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    #[default]
    Blade,
    Pen,
    /// A scoring or embossing stylus: a rounded point that presses a crease.
    Stylus,
}

impl ToolKind {
    /// What can go in the holder the blade isn't in.
    pub const OTHER: [ToolKind; 2] = [ToolKind::Pen, ToolKind::Stylus];

    pub fn label(self) -> &'static str {
        match self {
            ToolKind::Blade => "Blade",
            ToolKind::Pen => "Pen",
            ToolKind::Stylus => "Scoring stylus",
        }
    }

    /// Its name in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            ToolKind::Blade => "blade",
            ToolKind::Pen => "pen",
            ToolKind::Stylus => "scoring stylus",
        }
    }

    /// A round point rather than a blade: set up as a pen is, with nothing to swivel.
    pub fn is_point(self) -> bool {
        matches!(self, ToolKind::Pen | ToolKind::Stylus)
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
            // Firm and slow, to press a crease into card without tearing it: a starting
            // point to try on a spare piece.
            stylus_force: 20,
            stylus_speed: 5,
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_saved_before_there_were_tools_load_with_the_pen_in() {
        let t: Tools = serde_json::from_str(r#"{"score_force":12}"#).unwrap();
        assert_eq!(t, Tools { score_force: 12, ..Tools::default() });
        assert_eq!(t.other_holder, ToolKind::Pen);
        let t = Tools { other_holder: ToolKind::Stylus, ..Tools::default() };
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains(r#""other_holder":"stylus""#), "{json}");
        assert_eq!(serde_json::from_str::<Tools>(&json).unwrap(), t);
        assert_eq!((other_holder(1), other_holder(2)), (2, 1));
    }
}
