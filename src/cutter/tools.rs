//! Settings for what a job does besides cutting: for now, how folds are scored.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    /// Folds are scored with a light pass of the blade: this force, 1–33…
    pub score_force: u32,
    /// …and this AutoBlade depth, shallow enough to crease the material without cutting it.
    pub score_depth: u32,
}

impl Default for Tools {
    fn default() -> Self {
        Self { score_force: 10, score_depth: 1 }
    }
}
