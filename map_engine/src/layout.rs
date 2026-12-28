//! Matching the pattern a set of points forms on screen against a map's layout.

use crate::data::{Location, Map};
use crate::sample::Transform;
use crate::shapes::Shape;
use rayon::prelude::*;

/// How far a shape may be from its location, in map units.
const TOLERANCE: f32 = 9.0;
/// How far the directions of two pairs may differ, in radians.
const ANGLE: f32 = 0.02;
/// How many pairs of shapes are tried, strongest first.
const PAIRS: usize = 500;
/// How many different transforms are returned per map.
const GUESSES: usize = 3;

/// The same point in the screenshot and on the map.
#[derive(Debug, Clone, Copy)]
pub struct PointPair {
    pub pixel: (f32, f32),
    pub view: (f32, f32),
}

/// The way from one location of a map to another.
struct Direction<'a> {
    angle: f32,
    length: f32,
    from: &'a Location,
}

#[derive(Clone, Copy)]
struct Scored {
    score: f32,
    t: Transform,
}

/// Transforms under which the shapes line up with the map's locations, best first.
///
/// The map is never rotated or stretched, so any two shapes must point in the same
/// direction as the two locations they stand for. That pins down scale and offset.
pub fn match_layout(shapes: &[Shape], map: &Map) -> Vec<Transform> {
    let directions = directions(map);
    let mut found: Vec<Scored> = strongest_pairs(shapes)
        .into_par_iter()
        .flat_map_iter(|(a, b)| best_for_pair(shapes, map, &directions, a, b))
        .collect();
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut out: Vec<Transform> = Vec::new();
    for Scored { t, .. } in found {
        let pairs = pair_up(shapes, map, t);
        if pairs.len() < 3 {
            continue;
        }
        let t = fit(&pairs);
        if out
            .iter()
            .all(|o| (o.scale / t.scale - 1.0).abs() > 0.01 || (o.tx - t.tx).hypot(o.ty - t.ty) > 6.0)
        {
            out.push(t);
        }
        if out.len() == GUESSES {
            break;
        }
    }
    out
}

/// Between all locations of a map, both ways, sorted by angle.
fn directions(map: &Map) -> Vec<Direction<'_>> {
    let mut out = Vec::new();
    for (i, a) in map.locations.iter().enumerate() {
        for b in &map.locations[i + 1..] {
            for (from, to) in [(a, b), (b, a)] {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                out.push(Direction {
                    angle: dy.atan2(dx),
                    length: dx.hypot(dy),
                    from,
                });
            }
        }
    }
    out.sort_by(|a, b| a.angle.total_cmp(&b.angle));
    out
}

/// Pairs of icon-like shapes that are far apart, which gives the most precise direction.
fn strongest_pairs(shapes: &[Shape]) -> Vec<(&Shape, &Shape)> {
    let mut pairs = Vec::new();
    for (i, a) in shapes.iter().enumerate() {
        for b in &shapes[i + 1..] {
            pairs.push((a.score * b.score * (a.x - b.x).hypot(a.y - b.y).sqrt(), a, b));
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    pairs.into_iter().take(PAIRS).map(|(_, a, b)| (a, b)).collect()
}

/// The best transform that puts `a` and `b` on two locations of the map.
fn best_for_pair(shapes: &[Shape], map: &Map, directions: &[Direction], a: &Shape, b: &Shape) -> Option<Scored> {
    let (angle, length) = ((b.y - a.y).atan2(b.x - a.x), (b.x - a.x).hypot(b.y - a.y));
    let first = directions.partition_point(|d| d.angle < angle - ANGLE);
    let mut best: Option<Scored> = None;
    for d in directions[first..].iter().take_while(|d| d.angle < angle + ANGLE) {
        let scale = d.length / length;
        if !(0.2..5.0).contains(&scale) {
            continue;
        }
        let t = Transform {
            scale,
            tx: d.from.x - scale * a.x,
            ty: d.from.y - scale * a.y,
        };
        let score = agreement(shapes, map, t);
        if best.is_none_or(|b| score > b.score) {
            best = Some(Scored { score, t });
        }
    }
    best
}

/// The closest shape to each location that has one.
fn pair_up(shapes: &[Shape], map: &Map, t: Transform) -> Vec<PointPair> {
    map.locations
        .iter()
        .filter_map(|l| {
            let near = shapes.iter().map(|s| {
                let (x, y) = t.to_view(s.x, s.y);
                ((x - l.x).hypot(y - l.y), s)
            });
            let (d, s) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
            (d < TOLERANCE).then_some(PointPair {
                pixel: (s.x, s.y),
                view: (l.x + 0.5, l.y + 0.5),
            })
        })
        .collect()
}

/// How well the shapes cover the map's locations.
fn agreement(shapes: &[Shape], map: &Map, t: Transform) -> f32 {
    map.locations
        .iter()
        .map(|l| {
            shapes
                .iter()
                .map(|s| {
                    let (x, y) = t.to_view(s.x, s.y);
                    let d = (x - l.x).hypot(y - l.y);
                    if d < TOLERANCE {
                        s.score * (1.0 - 0.5 * d / TOLERANCE)
                    } else {
                        0.0
                    }
                })
                .fold(0.0, f32::max)
        })
        .sum()
}

/// Least-squares scale and offset.
pub fn fit(pairs: &[PointPair]) -> Transform {
    let mean = |of: fn(&PointPair) -> f32| pairs.iter().map(of).sum::<f32>() / pairs.len() as f32;
    let pixel = (mean(|p| p.pixel.0), mean(|p| p.pixel.1));
    let view = (mean(|p| p.view.0), mean(|p| p.view.1));
    let (mut cov, mut var) = (0.0, 0.0);
    for p in pairs {
        let (dx, dy) = (p.pixel.0 - pixel.0, p.pixel.1 - pixel.1);
        cov += dx * (p.view.0 - view.0) + dy * (p.view.1 - view.1);
        var += dx * dx + dy * dy;
    }
    let scale = cov / var.max(1e-6);
    Transform {
        scale,
        tx: view.0 - scale * pixel.0,
        ty: view.1 - scale * pixel.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_recovers_the_transform() {
        let want = Transform {
            scale: 0.8,
            tx: -120.0,
            ty: 35.0,
        };
        let pairs = [(100.0, 200.0), (1800.0, 300.0), (900.0, 1000.0), (400.0, 700.0)].map(|pixel| PointPair {
            pixel,
            view: want.to_view(pixel.0, pixel.1),
        });
        let got = fit(&pairs);
        assert!((got.scale - want.scale).abs() < 1e-4, "{got:?}");
        assert!((got.tx - want.tx).hypot(got.ty - want.ty) < 0.05, "{got:?}");
    }
}
