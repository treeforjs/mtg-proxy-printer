//! Flatten: shapes made into one printed piece. The shapes print as they are, and only the
//! outline round them all is cut, so a picture made of many shapes comes out as one sticker
//! rather than in pieces. The shapes are kept inside the piece, so it can be taken apart
//! again.

use super::geom::{self, Affine};
use super::{Design, Kind, Shape, trace};

/// Whether the shapes can be flattened: at least one of them shown has an inside.
pub fn can_flatten(design: &Design, ids: &[u64]) -> bool {
    design.shapes.iter().any(|s| ids.contains(&s.id) && !s.hidden && s.is_closed())
}

/// Whether any of the shapes is a flattened one, to take apart.
pub fn can_unflatten(design: &Design, ids: &[u64]) -> bool {
    design.shapes.iter().any(|s| ids.contains(&s.id) && !s.parts.is_empty())
}

/// Make the shapes shown (and those grouped with them) into one shape that prints them and
/// cuts round them all, where the topmost of them was. It prints, whether they did or not.
/// Returns its id.
pub fn flatten(design: &mut Design, ids: &[u64]) -> Result<u64, String> {
    let all = design.with_groups(ids);
    let chosen: Vec<&Shape> = design.shapes.iter().filter(|s| all.contains(&s.id) && !s.hidden).collect();
    if chosen.is_empty() {
        return Err("Select the shapes to flatten.".into());
    }
    if !chosen.iter().any(|s| s.is_closed()) {
        return Err("A line has no inside to print. Flatten it with a shape, such as a square or text.".into());
    }
    let loops = trace::outline(&chosen, 0.0);
    if loops.is_empty() {
        return Err("These shapes are too small to flatten.".into());
    }
    let name = match chosen.as_slice() {
        [one] => one.name.clone(),
        _ => "Flattened".to_owned(),
    };
    let mut piece = Shape::from_path(&geom::from_polys(&loops), &name);
    let (cx, cy) = (piece.x, piece.y);
    piece.parts = chosen.iter().map(|s| Shape { x: s.x - cx, y: s.y - cy, ..(*s).clone() }).collect();
    piece.colour = chosen.first().map_or(piece.colour, |s| s.colour);
    piece.print = true;
    let gone: Vec<u64> = chosen.iter().map(|s| s.id).collect();
    let top = design.shapes.iter().rposition(|s| gone.contains(&s.id)).unwrap_or(0);
    let below = design.shapes.iter().take(top).filter(|s| !gone.contains(&s.id)).count();
    design.shapes.retain(|s| !gone.contains(&s.id));
    piece.id = design.new_id();
    piece.name = design.fresh_name(&piece.name);
    let id = piece.id;
    design.shapes.insert(below.min(design.shapes.len()), piece);
    Ok(id)
}

/// Take flattened shapes apart: the shapes they were made of back where they are now, as
/// they were before. Returns their ids.
pub fn unflatten(design: &mut Design, ids: &[u64]) -> Vec<u64> {
    let mut out = Vec::new();
    while let Some(at) = design.shapes.iter().position(|s| ids.contains(&s.id) && !s.parts.is_empty()) {
        let piece = design.shapes.remove(at);
        let m = piece.matrix();
        let mut groups: Vec<(u64, u64)> = Vec::new();
        for (k, part) in piece.parts.into_iter().enumerate() {
            let mut s = place(part, &m);
            s.group = match piece.group {
                // A flattened shape grouped with others brings its shapes into that group.
                Some(g) => Some(g),
                // Groups inside it come back as groups of their own, so copies don't merge.
                None => s.group.map(|g| match groups.iter().find(|(old, _)| *old == g) {
                    Some(&(_, new)) => new,
                    None => {
                        let new = design.new_id();
                        groups.push((g, new));
                        new
                    }
                }),
            };
            s.id = design.new_id();
            s.name = design.fresh_name(&s.name);
            out.push(s.id);
            design.shapes.insert((at + k).min(design.shapes.len()), s);
        }
    }
    out
}

/// A shape placed on a flattened one, placed on the mat instead: `m` is the flattened
/// shape's place. Its own turn and stretch take the flattened shape's in, while they can;
/// stretched one way and turned another, it becomes the outline it has.
fn place(mut s: Shape, m: &Affine) -> Shape {
    let full = s.matrix().then(m);
    let [a, b, c, d, e, f] = full.0;
    (s.x, s.y) = (e, f);
    let (across, down) = (a.hypot(b), c.hypot(d));
    let square = across > 1e-12 && down > 1e-12 && ((a * c + b * d) / (across * down)).abs() < 1e-9;
    if square {
        // Stretched, then turned: keep its own mirroring across where the turn allows.
        let sx = if s.sx < 0.0 { -across } else { across };
        let rotation = (b / sx).atan2(a / sx).to_degrees();
        let r = rotation.to_radians();
        let sy = -c * r.sin() + d * r.cos();
        // Without the last bit of rounding, so a shape turned and back is as it was.
        let tidy = |v: f64| (v * 1e9).round() / 1e9;
        (s.sx, s.sy, s.rotation) = (tidy(sx), tidy(sy), tidy(rotation.rem_euclid(360.0)) % 360.0);
        return s;
    }
    // Skewed: no turn and stretch says it, so it keeps the outline, and its own shapes
    // go with it.
    let outline = geom::transform(&s.kind.outline(), &full);
    let (d, (x, y)) = geom::centred(&outline);
    let to_local = full.then(&Affine::translate(-x, -y));
    s.parts = std::mem::take(&mut s.parts).into_iter().map(|p| place(p, &to_local)).collect();
    s.kind = Kind::Path { d };
    (s.x, s.y, s.rotation, s.sx, s.sy) = (x, y, 0.0, 1.0, 1.0);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::Bounds;
    use crate::design::render::{self, Placement};

    fn design() -> (Design, u64, u64, u64) {
        let mut d = Design::default();
        let a = d.add(Shape::new(Kind::Rect { w: 40.0, h: 20.0, corner: 0.0 }, (50.0, 50.0)));
        let b = d.add(Shape::new(Kind::Ellipse { w: 20.0, h: 20.0 }, (70.0, 50.0)));
        let line = d.add(Shape::new(Kind::Line { length: 30.0 }, (150.0, 150.0)));
        (d, a, b, line)
    }

    #[test]
    fn flattened_shapes_print_as_they_were_and_cut_only_round_them_all() {
        let (mut d, a, b, line) = design();
        d.get_mut(b).unwrap().colour = [10, 200, 30];
        let before = render::render(&d, 200, 200, &Placement { scale: 1.0, origin: (0.0, 0.0) }, 1.0).unwrap();
        let id = flatten(&mut d, &[a, b]).unwrap();
        assert_eq!(d.shapes.len(), 2, "the line, and the piece");
        assert_eq!(d.shapes[1].id, line, "where the topmost was: the line stays on top");
        let piece = d.get(id).unwrap();
        assert!(piece.print && piece.is_closed() && piece.parts.len() == 2);
        // It cuts one outline, round the rectangle and the circle's far side.
        let cuts: Vec<_> = crate::design::cut::pieces(&d).into_iter().filter(|p| p.shape == id).collect();
        assert_eq!(cuts.len(), 1);
        let bx = Bounds::of_points(&cuts[0].poly.pts).unwrap();
        for (got, want) in [(bx.x0, 30.0), (bx.y0, 40.0), (bx.x1, 80.0), (bx.y1, 60.0)] {
            assert!((got - want).abs() < 0.15, "{bx:?}");
        }
        // And looks the same: the circle still green, over the rectangle.
        let after = render::render(&d, 200, 200, &Placement { scale: 1.0, origin: (0.0, 0.0) }, 1.0).unwrap();
        assert_eq!(after.pixel(70, 50), before.pixel(70, 50));
        assert_eq!(after.pixel(40, 50), before.pixel(40, 50));
        assert_eq!(after.pixel(90, 50).map(|p| p.alpha()), Some(0));
    }

    #[test]
    fn a_flattened_shape_moves_and_turns_as_one_and_comes_apart_where_it_went() {
        let (mut d, a, b, _) = design();
        d.get_mut(a).unwrap().rotation = 10.0;
        d.get_mut(b).unwrap().sx = -1.0;
        let original: Vec<Shape> = [a, b].iter().map(|i| d.get(*i).unwrap().clone()).collect();
        let id = flatten(&mut d, &[a, b]).unwrap();
        let (px, py) = (d.get(id).unwrap().x, d.get(id).unwrap().y);
        // Turned a quarter about its own middle, and moved 10 mm across.
        d.rotate_about(&[id], (px, py), 90.0);
        d.move_by(&[id], 10.0, 0.0);
        let parts = unflatten(&mut d, &[id]);
        assert_eq!(parts.len(), 2);
        assert!(d.get(id).is_none());
        let m = Affine::translate(-px, -py).then(&Affine::rotate(90.0)).then(&Affine::translate(px + 10.0, py));
        for (new, old) in parts.iter().map(|i| d.get(*i).unwrap()).zip(&original) {
            assert_eq!(new.kind, old.kind, "still the shape it was");
            let (ex, ey) = m.apply((old.x, old.y));
            assert!((new.x - ex).abs() < 1e-9 && (new.y - ey).abs() < 1e-9);
            assert!((new.rotation - (old.rotation + 90.0).rem_euclid(360.0)).abs() < 1e-9, "{} {}", new.rotation, old.rotation);
            assert_eq!((new.sx, new.sy), (old.sx, old.sy));
            assert!(!new.print, "they print as they did");
            // Every point of its outline is where the turned piece had it.
            let want = geom::flatten(&geom::transform(&old.world(), &m), geom::TOLERANCE_MM);
            for (w, g) in want.iter().zip(new.polys()) {
                assert_eq!(w.pts.len(), g.pts.len());
                assert!(w.pts.iter().zip(&g.pts).all(|(p, q)| geom::dist(*p, *q) < 1e-6));
            }
        }
    }

    #[test]
    fn stretched_and_turned_shapes_come_apart_as_the_outline_they_had() {
        let (mut d, a, _, _) = design();
        d.get_mut(a).unwrap().rotation = 30.0;
        let id = flatten(&mut d, &[a]).unwrap();
        let piece = d.get_mut(id).unwrap();
        piece.sx = 2.0;
        let want = Bounds::of_polys(&geom::flatten(&geom::transform(&piece.parts[0].world(), &piece.matrix()), geom::TOLERANCE_MM)).unwrap();
        let parts = unflatten(&mut d, &[id]);
        let s = d.get(parts[0]).unwrap();
        assert!(matches!(s.kind, Kind::Path { .. }), "a skewed rectangle is no rectangle");
        let got = s.bounds().unwrap();
        for (g, w) in [(got.x0, want.x0), (got.y0, want.y0), (got.x1, want.x1), (got.y1, want.y1)] {
            assert!((g - w).abs() < 1e-6, "{got:?} {want:?}");
        }
    }

    #[test]
    fn groups_flatten_whole_and_come_back_as_groups_of_their_own() {
        let (mut d, a, b, line) = design();
        let g = d.group(&[a, b]).unwrap();
        assert!(!can_flatten(&d, &[line]), "a line alone has nothing to print");
        assert!(flatten(&mut d, &[line]).is_err());
        let id = flatten(&mut d, &[a]).unwrap();
        assert!(d.get(b).is_none(), "the whole group went in");
        assert!(can_unflatten(&d, &[id]) && !can_unflatten(&d, &[line]));
        let copy = d.duplicate(&[id], 5.0)[0];
        let first = unflatten(&mut d, &[id]);
        let second = unflatten(&mut d, &[copy]);
        let group = |i: &u64| d.get(*i).unwrap().group;
        assert!(group(&first[0]).is_some() && group(&first[0]) == group(&first[1]));
        assert!(group(&second[0]).is_some() && group(&second[0]) != group(&first[0]), "copies stay apart");
        assert_ne!(group(&first[0]), Some(g));
    }

    #[test]
    fn a_flattened_shape_saves_and_loads_with_its_shapes() {
        let (mut d, a, b, _) = design();
        let id = flatten(&mut d, &[a, b]).unwrap();
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"parts\":["), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert_eq!(back.get(id).unwrap().parts, d.get(id).unwrap().parts);
        // Shapes that aren't flattened don't mention it.
        let plain = serde_json::to_string(&back.get(id).unwrap().parts[0]).unwrap();
        assert!(!plain.contains("parts"), "{plain}");
    }
}
