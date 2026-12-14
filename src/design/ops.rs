//! What the cutter does with each shape: cut it out, or score a fold along it.

use super::Op;

impl Op {
    /// The operations to choose from, in the order the inspector lists them.
    pub const CHOICES: [Op; 2] = [Op::Cut, Op::Score];

    pub fn label(self) -> &'static str {
        match self {
            Op::Cut => "Cut",
            Op::Score => "Score a fold",
            Op::Draw => "Draw with a pen",
            Op::Perforate { .. } => "Perforate",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Op::Cut => "Cut the outline out with the blade.",
            Op::Score => "Press a crease along the line to fold it neatly, without cutting through.",
            Op::Draw => "Draw the outline with a pen instead of cutting it.",
            Op::Perforate { .. } => "Cut in dashes, leaving bridges, so it tears or folds along the line.",
        }
    }

    /// Whether the shape shows filled: only what's cut out. A fold or a pen line is its line.
    pub fn fills(self) -> bool {
        self == Op::Cut
    }

    /// Whether the blade goes through the material along it.
    pub fn cuts(self) -> bool {
        matches!(self, Op::Cut | Op::Perforate { .. })
    }

    /// The same operation, whatever its settings.
    pub fn same_as(self, other: Op) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Design, Kind, Shape};

    #[test]
    fn old_designs_cut_and_new_operations_save() {
        // Saved before there were operations, or with the only one there was.
        let old = r#"{"shapes":[{"id":1,"name":"Line","type":"line","length":20.0,"x":10.0,"y":10.0,"colour":[0,0,0]},
            {"id":2,"name":"Square","type":"rect","w":5.0,"h":5.0,"x":10.0,"y":10.0,"colour":[0,0,0],"op":"cut"}]}"#;
        let d: Design = serde_json::from_str(old).unwrap();
        assert!(d.shapes.iter().all(|s| s.op == Op::Cut));
        let mut d = Design::default();
        for op in [Op::Cut, Op::Score, Op::Draw, Op::Perforate { cut: 2.0, gap: 1.0 }] {
            d.add(Shape { op, ..Shape::new(Kind::Line { length: 20.0 }, (50.0, 50.0)) });
        }
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""op":"cut""#) && json.contains(r#""op":"score""#) && json.contains(r#""op":"draw""#), "{json}");
        assert!(json.contains(r#""op":{"perforate":{"cut":2.0,"gap":1.0}}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn only_cut_shapes_fill_and_are_hit_inside() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, (50.0, 50.0)));
        assert_eq!(d.hit((50.0, 50.0), 0.5), Some(id));
        d.get_mut(id).unwrap().op = Op::Score;
        assert_eq!(d.hit((50.0, 50.0), 0.5), None, "a fold is only its line");
        assert_eq!(d.hit((60.0, 50.0), 0.5), Some(id));
        assert!(Op::Perforate { cut: 1.0, gap: 1.0 }.cuts() && !Op::Score.cuts());
        assert!(Op::Perforate { cut: 1.0, gap: 1.0 }.same_as(Op::Perforate { cut: 3.0, gap: 2.0 }));
    }
}
