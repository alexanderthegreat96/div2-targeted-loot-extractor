//! Finding out which map is shown and where it sits in the screenshot.
//!
//! 1. Try the game's default view (map centred, scaled to the screen height or width).
//! 2. If that does not fit, find icon-like shapes anywhere on screen and match the
//!    pattern they form against each map's layout. Works for any zoom, pan and aspect ratio.

use crate::data::{Data, Map, TIGHT, VIEW_H, VIEW_W};
use crate::field::{Field, Placement};
use crate::matcher::{quick, Quick};
use crate::math::{dot, normalize};
use crate::sample::{greenness, patch, whiteness, Transform};
use image::RgbImage;
use rayon::prelude::*;

/// Icon sizes to try, relative to the reference. The bank itself covers about +-15% around each.
/// The first two only matter when zoomed in, if the game keeps icons at a fixed screen size.
const ICON_SCALES: [f32; 7] = [0.28, 0.39, 0.53, 0.72, 1.0, 1.36, 1.85];
/// Quick score at which a location counts as really showing an icon.
const HIT: f32 = 0.68;

pub struct Located<'a> {
    pub map: &'a Map,
    pub placement: Placement,
    pub hits: usize,
    pub visible: usize,
    pub method: &'static str,
    /// Mission icons as first seen: (x, y, match).
    found: Vec<(f32, f32, Quick)>,
}

impl Located<'_> {
    fn share(&self) -> f32 {
        self.hits as f32 / self.visible.max(1) as f32
    }
    /// Enough icons where this map has them that it cannot be a coincidence.
    fn convincing(&self) -> bool {
        self.hits >= 5 && self.share() >= 0.4
    }
}

pub fn locate<'a>(img: &RgbImage, data: &'a Data, only: Option<&str>) -> Option<Located<'a>> {
    let maps: Vec<&Map> = data.maps.iter().filter(|m| only.is_none_or(|id| m.id == id)).collect();
    let mut views = vec![default_view(img, VIEW_H / img.height() as f32)];
    let by_width = default_view(img, VIEW_W / img.width() as f32);
    if (by_width.scale / views[0].scale - 1.0).abs() > 0.01 {
        views.push(by_width);
    }
    let guesses = maps.iter().flat_map(|&m| views.iter().map(move |&t| (m, t))).collect();
    if let Some(best) = best_fit(img, data, guesses, "default view") {
        if best.convincing() {
            return Some(refine(img, data, best));
        }
    }
    let shapes = find_shapes(img, data);
    let guesses = maps
        .par_iter()
        .flat_map_iter(|m| match_layout(&shapes, m).into_iter().map(|t| (*m, t)))
        .collect();
    best_fit(img, data, guesses, "pattern search")
        .map(|b| refine(img, data, b))
        .filter(Located::convincing)
}

/// Map units per pixel when the whole map is shown.
fn default_scale(img: &RgbImage) -> f32 {
    (VIEW_H / img.height() as f32).max(VIEW_W / img.width() as f32)
}

fn default_view(img: &RgbImage, scale: f32) -> Transform {
    Transform {
        scale,
        tx: (VIEW_W - img.width() as f32 * scale) / 2.0,
        ty: (VIEW_H - img.height() as f32 * scale) / 2.0,
    }
}

/// Look for icons where each guess says they should be, and keep the guess that finds most.
fn best_fit<'a>(
    img: &RgbImage,
    data: &Data,
    guesses: Vec<(&'a Map, Transform)>,
    method: &'static str,
) -> Option<Located<'a>> {
    // A few locations at low detail are enough to tell a right guess from a wrong one.
    let mut rough: Vec<_> = guesses
        .into_par_iter()
        .map(|(map, t)| {
            let (mission, a) = icon_scale(img, data, map, t, false);
            let (district, b) = icon_scale(img, data, map, t, true);
            (a + 0.5 * b, map, Placement { t, mission, district })
        })
        .collect();
    rough.sort_by(|a, b| b.0.total_cmp(&a.0));
    rough
        .into_par_iter()
        .take(2)
        .filter_map(|(_, map, mut placement)| {
            let (mut hits, mut visible, mut missions) = (0, 0, Vec::new());
            for area in [false, true] {
                let found = quick_pass(img, data, map, placement, area, 1, 1);
                hits += found.iter().filter(|q| q.2.score >= HIT).count();
                visible += found.len();
                // Centre the bank's size range on the size actually seen.
                let k = mean_size(&found).unwrap_or(1.0);
                if area {
                    placement.district *= k;
                } else {
                    // Offsets were measured at the old size.
                    missions = found;
                    missions
                        .iter_mut()
                        .for_each(|m| (m.2.dx, m.2.dy) = (m.2.dx / k, m.2.dy / k));
                    placement.mission *= k;
                }
            }
            (visible > 0).then_some(Located {
                map,
                placement,
                hits,
                visible,
                method,
                found: missions,
            })
        })
        .max_by(|a, b| (a.hits as f32 * a.share()).total_cmp(&(b.hits as f32 * b.share())))
}

/// The icon size that makes a sample of locations most readable, with its mean score.
fn icon_scale(img: &RgbImage, data: &Data, map: &Map, t: Transform, area: bool) -> (f32, f32) {
    let total = map.locations.iter().filter(|l| l.area == area).count();
    let every = total.div_ceil(6).max(1);
    let zoomed_in = t.scale < 0.95 * default_scale(img);
    ICON_SCALES[if zoomed_in { 0 } else { 2 }..]
        .par_iter()
        .map(|&k| {
            let r = quick_pass(
                img,
                data,
                map,
                Placement {
                    t,
                    mission: k,
                    district: k,
                },
                area,
                every,
                0,
            );
            (k, r.iter().map(|q| q.2.score).sum::<f32>() / r.len().max(3) as f32)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

fn mean_size(found: &[(f32, f32, Quick)]) -> Option<f32> {
    let hits: Vec<f32> = found
        .iter()
        .filter(|q| q.2.score >= HIT)
        .map(|q| crate::data::SIZES[q.2.size])
        .collect();
    (!hits.is_empty()).then(|| hits.iter().sum::<f32>() / hits.len() as f32 / 38.0)
}

/// Best quick match at each visible location: (x, y, match).
fn quick_pass(
    img: &RgbImage,
    data: &Data,
    map: &Map,
    p: Placement,
    area: bool,
    every: usize,
    detail: u8,
) -> Vec<(f32, f32, Quick)> {
    let wanted: Vec<_> = map.locations.iter().filter(|l| l.area == area).step_by(every).collect();
    wanted
        .into_par_iter()
        .filter_map(|l| Some((l.x, l.y, quick(&Field::read(img, map, l, p)?, data, detail)[0].1)))
        .collect()
}

/// Nudge the transform so that the icons found line up exactly.
fn refine<'a>(img: &RgbImage, data: &Data, mut at: Located<'a>) -> Located<'a> {
    let p = at.placement;
    let unit = at.map.mission_unit * p.mission / 36.0;
    let pairs: Vec<[f32; 4]> = at
        .found
        .iter()
        .filter(|q| q.2.score >= HIT)
        .map(|(x, y, q)| {
            let (px, py) = p.t.to_pixel(x + 0.5 + q.dx * unit, y + 0.5 + q.dy * unit);
            [px, py, x + 0.5, y + 0.5]
        })
        .collect();
    if pairs.len() < 4 {
        return at;
    }
    let refined = Placement { t: fit(&pairs), ..p };
    // Already lined up to within a pixel or so: nothing to gain.
    let shift = pairs.iter().map(|q| {
        let (a, b) = (p.t.to_view(q[0], q[1]), refined.t.to_view(q[0], q[1]));
        (a.0 - b.0).hypot(a.1 - b.1)
    });
    if shift.fold(0.0, f32::max) < 1.5 * unit {
        return at;
    }
    let score = |p| {
        quick_pass(img, data, at.map, p, false, 1, 1)
            .iter()
            .map(|q| q.2.score)
            .sum::<f32>()
    };
    if score(refined) > score(p) {
        at.placement = refined;
    }
    at
}

/// Least-squares scale and offset from [pixel x, pixel y, view x, view y] pairs.
fn fit(pairs: &[[f32; 4]]) -> Transform {
    let n = pairs.len() as f32;
    let m: [f32; 4] = std::array::from_fn(|i| pairs.iter().map(|p| p[i]).sum::<f32>() / n);
    let (mut cov, mut var) = (0.0, 0.0);
    for p in pairs {
        let (dx, dy) = (p[0] - m[0], p[1] - m[1]);
        cov += dx * (p[2] - m[2]) + dy * (p[3] - m[3]);
        var += dx * dx + dy * dy;
    }
    let scale = cov / var.max(1e-6);
    Transform {
        scale,
        tx: m[2] - scale * m[0],
        ty: m[3] - scale * m[1],
    }
}

/// Something on screen that looks like a loot icon.
#[derive(Debug, Clone, Copy)]
struct Shape {
    x: f32,
    y: f32,
    score: f32,
}

fn find_shapes(img: &RgbImage, data: &Data) -> Vec<Shape> {
    // Work at roughly 720 lines, whatever the input is.
    let f = (img.height() as f32 / 720.0).round().max(1.0) as usize;
    let (w, h) = (img.width() as usize / f, img.height() as usize / f);
    let raw = img.as_raw();
    let stride = img.width() as usize * 3;
    let small: Vec<[f32; 3]> = (0..h)
        .into_par_iter()
        .flat_map_iter(|y| {
            (0..w).map(move |x| {
                let mut c = [0u32; 3];
                for r in y * f..(y + 1) * f {
                    for px in raw[r * stride + x * f * 3..][..f * 3].chunks_exact(3) {
                        (0..3).for_each(|i| c[i] += u32::from(px[i]));
                    }
                }
                c.map(|v| v as f32 / (f * f) as f32)
            })
        })
        .collect();
    let jobs: Vec<(usize, usize)> = [0, 1].into_iter().flat_map(|c| [1, 2, 4].map(|gap| (c, gap))).collect();
    let mut shapes: Vec<Shape> = jobs
        .into_par_iter()
        .flat_map_iter(|(channel, gap)| {
            let v: Vec<f32> = small
                .iter()
                .map(|&c| {
                    if channel == 0 {
                        whiteness(c)
                    } else {
                        greenness(c, false)
                    }
                })
                .collect();
            let mask = bright(&v, w, h, if channel == 0 { 60.0 } else { 45.0 });
            let boxes = blobs(&mask, w, h, gap);
            boxes
                .into_iter()
                .filter_map(|[x0, y0, x1, y1]| {
                    let (bw, bh) = ((x1 - x0) as f32, (y1 - y0) as f32);
                    let side = bw.max(bh);
                    if side < 9.0 || side > h as f32 * 0.2 || bw.min(bh) < side * 0.25 {
                        return None;
                    }
                    let (x, y) = ((x0 + x1) as f32 / 2.0 * f as f32, (y0 + y1) as f32 / 2.0 * f as f32);
                    let score = looks_like_icon(img, data, channel, x, y, side / 2.0 * f as f32);
                    (score > 0.62).then_some(Shape { x, y, score })
                })
                .collect::<Vec<_>>()
        })
        .collect();
    shapes.sort_by(|a, b| b.score.total_cmp(&a.score));
    let near = img.height() as f32 * 0.008;
    let mut kept: Vec<Shape> = Vec::new();
    for s in shapes {
        if kept.len() < 60 && kept.iter().all(|k| (k.x - s.x).hypot(k.y - s.y) > near) {
            kept.push(s);
        }
    }
    kept
}

fn looks_like_icon(img: &RgbImage, data: &Data, channel: usize, x: f32, y: f32, half: f32) -> f32 {
    let mut v: Vec<f32> = patch(img, x, y, half, TIGHT)
        .into_iter()
        .map(|c| {
            if channel == 0 {
                whiteness(c)
            } else {
                greenness(c, false).max(0.0)
            }
        })
        .collect();
    normalize(&mut v);
    (0..data.items.len())
        .filter(|&i| data.items[i].channel() == channel)
        .map(|i| dot(&v, data.tight(i)))
        .fold(0.0, f32::max)
}

/// Pixels clearly above their surroundings.
fn bright(v: &[f32], w: usize, h: usize, by: f32) -> Vec<bool> {
    let mut sums = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0.0;
        for x in 0..w {
            row += f64::from(v[y * w + x]);
            sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
        }
    }
    let r = 30;
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
            let at = |x: usize, y: usize| sums[y * (w + 1) + x];
            let mean = (at(x1, y1) - at(x0, y1) - at(x1, y0) + at(x0, y0)) / ((x1 - x0) * (y1 - y0)) as f64;
            v[i] > mean as f32 + by
        })
        .collect()
}

/// Bounding boxes of connected pixels, bridging gaps of up to `gap` pixels.
fn blobs(mask: &[bool], w: usize, h: usize, gap: usize) -> Vec<[usize; 4]> {
    let mut seen = vec![false; mask.len()];
    let (mut stack, mut out) = (Vec::new(), Vec::new());
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut b = [w, h, 0, 0];
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            for ny in y.saturating_sub(gap)..(y + gap + 1).min(h) {
                for nx in x.saturating_sub(gap)..(x + gap + 1).min(w) {
                    let n = ny * w + nx;
                    if mask[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        out.push(b);
    }
    out
}

/// Transforms under which the shapes line up with the map's locations, best first.
///
/// The map is never rotated or stretched, so any two shapes must point in the same
/// direction as the two locations they stand for. That pins down scale and offset.
fn match_layout(shapes: &[Shape], map: &Map) -> Vec<Transform> {
    const TOLERANCE: f32 = 9.0;
    let locs = &map.locations;
    let mut refs = Vec::new();
    for (i, a) in locs.iter().enumerate() {
        for b in &locs[i + 1..] {
            for (a, b) in [(a, b), (b, a)] {
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                refs.push((dy.atan2(dx), dx.hypot(dy), a));
            }
        }
    }
    refs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut pairs = Vec::new();
    for (i, a) in shapes.iter().enumerate() {
        for b in &shapes[i + 1..] {
            pairs.push((a.score * b.score * (a.x - b.x).hypot(a.y - b.y).sqrt(), a, b));
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut found: Vec<(f32, Transform)> = pairs
        .par_iter()
        .take(500)
        .flat_map_iter(|(_, a, b)| {
            let (angle, len) = ((b.y - a.y).atan2(b.x - a.x), (b.x - a.x).hypot(b.y - a.y));
            let from = refs.partition_point(|r| r.0 < angle - 0.02);
            let mut best: Option<(f32, Transform)> = None;
            for (_, ref_len, at) in refs[from..].iter().take_while(|r| r.0 < angle + 0.02) {
                let scale = ref_len / len;
                // `view` units per screen height: about 1152 in the default view.
                if !(0.2..5.0).contains(&scale) {
                    continue;
                }
                let t = Transform {
                    scale,
                    tx: at.x - scale * a.x,
                    ty: at.y - scale * a.y,
                };
                let score = agreement(shapes, map, t, TOLERANCE);
                if best.as_ref().is_none_or(|b| score > b.0) {
                    best = Some((score, t));
                }
            }
            best
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Transform> = Vec::new();
    for (_, t) in found {
        let pairs = matches(shapes, map, t, TOLERANCE);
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
        if out.len() == 3 {
            break;
        }
    }
    out
}

fn matches(shapes: &[Shape], map: &Map, t: Transform, tolerance: f32) -> Vec<[f32; 4]> {
    map.locations
        .iter()
        .filter_map(|l| {
            let near = shapes.iter().map(|s| {
                let (x, y) = t.to_view(s.x, s.y);
                ((x - l.x).hypot(y - l.y), s)
            });
            let (d, s) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
            (d < tolerance).then_some([s.x, s.y, l.x + 0.5, l.y + 0.5])
        })
        .collect()
}

fn agreement(shapes: &[Shape], map: &Map, t: Transform, tolerance: f32) -> f32 {
    map.locations
        .iter()
        .map(|l| {
            shapes
                .iter()
                .map(|s| {
                    let (x, y) = t.to_view(s.x, s.y);
                    let d = (x - l.x).hypot(y - l.y);
                    if d < tolerance {
                        s.score * (1.0 - 0.5 * d / tolerance)
                    } else {
                        0.0
                    }
                })
                .fold(0.0, f32::max)
        })
        .sum()
}
