//! Settings for what a job does besides cutting: drawing with a pen, and scoring folds.

use serde::{Deserialize, Serialize};

/// What a stage of a job is done with, which decides how the cutter sets the tool up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolKind {
    #[default]
    Blade,
    Pen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    /// Folds are scored with a light pass of the blade: this force, 1–33…
    pub score_force: u32,
    /// …and this AutoBlade depth, shallow enough to crease the material without cutting it.
    pub score_depth: u32,
    /// A pen draws with this force, 1–33…
    pub pen_force: u32,
    /// …and this speed, 1–30.
    pub pen_speed: u32,
}

impl Default for Tools {
    fn default() -> Self {
        // The pen's force and speed are inkscape-silhouette's for its Pen media
        // (`silhouette/Graphtec.py`, `MEDIA`, 113).
        Self { score_force: 10, score_depth: 1, pen_force: 18, pen_speed: 10 }
    }
}
