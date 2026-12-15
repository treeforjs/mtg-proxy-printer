//! Guides: lines dragged out of the rulers, across or down the whole canvas, for shapes,
//! points and the pen to snap to. They're saved with the design, but never cut, printed or
//! exported: nothing but the canvas reads them.

use serde::{Deserialize, Serialize};

/// A guide dragged out of a ruler.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RulerGuide {
    /// A line down the canvas, this far across from the mat's top-left corner, in
    /// millimetres: dragged out of the left ruler.
    X(f64),
    /// A line across the canvas, this far down: dragged out of the top ruler.
    Y(f64),
}

impl RulerGuide {
    /// Where it is, across or down.
    pub fn at(self) -> f64 {
        match self {
            RulerGuide::X(v) | RulerGuide::Y(v) => v,
        }
    }

    /// The same guide, moved to `to`.
    pub fn moved(self, to: f64) -> Self {
        match self {
            RulerGuide::X(_) => RulerGuide::X(to),
            RulerGuide::Y(_) => RulerGuide::Y(to),
        }
    }
}

/// A design's guides, and how they're shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guides {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<RulerGuide>,
    /// Not shown, and nothing snaps to them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// They stay where they are: they can't be dragged about or away.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

impl Guides {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// What snaps to them: the guides down (where they are across), then the guides across
    /// (where they are down). Nothing while they're hidden.
    pub fn snap_lines(&self) -> (Vec<f64>, Vec<f64>) {
        let shown = self.lines.iter().filter(|_| !self.hidden);
        let xs = shown.clone().filter_map(|g| if let RulerGuide::X(x) = g { Some(*x) } else { None }).collect();
        let ys = shown.filter_map(|g| if let RulerGuide::Y(y) = g { Some(*y) } else { None }).collect();
        (xs, ys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::gpgl::CutSettings;
    use crate::design::{Design, Kind, Shape};

    #[test]
    fn guides_save_with_the_design_and_old_designs_load() {
        let mut d = Design::default();
        assert!(!serde_json::to_string(&d).unwrap().contains("guides"), "none, so nothing's saved");
        let old: Design = serde_json::from_str(r#"{"shapes":[],"snap":true,"next_id":1}"#).unwrap();
        assert!(old.guides.is_default());
        d.guides.lines = vec![RulerGuide::X(25.4), RulerGuide::Y(100.0)];
        d.guides.locked = true;
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""guides":{"lines":[{"x":25.4},{"y":100.0}],"locked":true}"#), "{json}");
        assert_eq!(serde_json::from_str::<Design>(&json).unwrap(), d);
    }

    #[test]
    fn hidden_guides_have_nothing_to_snap_to() {
        let mut g = Guides { lines: vec![RulerGuide::X(10.0), RulerGuide::Y(20.0), RulerGuide::X(30.0)], ..Guides::default() };
        assert_eq!(g.snap_lines(), (vec![10.0, 30.0], vec![20.0]));
        assert_eq!(RulerGuide::Y(20.0).moved(5.0), RulerGuide::Y(5.0));
        assert_eq!(RulerGuide::X(7.0).at(), 7.0);
        g.hidden = true;
        assert_eq!(g.snap_lines(), (Vec::new(), Vec::new()));
    }

    #[test]
    fn guides_are_never_cut_or_exported() {
        let mut d = Design::default();
        d.add(Shape::new(Kind::Rect { w: 40.0, h: 30.0, corner: 0.0 }, (60.0, 60.0)));
        d.add(Shape::new(Kind::Line { length: 50.0 }, (150.0, 150.0)));
        let mut with = d.clone();
        with.guides.lines = vec![RulerGuide::X(60.0), RulerGuide::Y(150.0), RulerGuide::Y(-20.0)];
        let job = |d: &Design| format!("{:?}", crate::design::cut::job(d, &CutSettings::default()));
        assert_eq!(job(&with), job(&d));
        assert_eq!(crate::design::export::svg(&with), crate::design::export::svg(&d));
        assert_eq!(crate::design::export::dxf(&with), crate::design::export::dxf(&d));
        assert_eq!(crate::design::export::pdf(&with, "t"), crate::design::export::pdf(&d, "t"));
    }
}
