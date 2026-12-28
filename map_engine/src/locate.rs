//! Finding out which map is shown and where it sits in the screenshot.
//!
//! 1. Try the game's default view (map centred, scaled to the screen height or width).
//! 2. If that does not fit, find icon-like shapes anywhere on screen and match the
//!    pattern they form against each map's layout. Works for any zoom, pan and aspect ratio.

use crate::data::{Data, Map, SIZES, VIEW_H, VIEW_W};
use crate::field::{Field, Placement};
use crate::layout::{fit, match_layout, PointPair};
use crate::matcher::{quick, Detail, Quick};
use crate::sample::Transform;
use crate::shapes::find_shapes;
use image::RgbImage;
use rayon::prelude::*;

/// Icon sizes to try, relative to the reference. The bank itself covers about +-15% around each.
/// The first two only matter when zoomed in, if the game keeps icons at a fixed screen size.
const ICON_SCALES: [f32; 7] = [0.28, 0.39, 0.53, 0.72, 1.0, 1.36, 1.85];
/// Quick score at which a location counts as really showing an icon.
const HIT: f32 = 0.68;
/// The middle of the bank's size range.
const MIDDLE_SIZE: f32 = SIZES[SIZES.len() / 2] as f32;

/// The best match at one location.
struct Sighting {
    /// Where the map has the location.
    x: f32,
    y: f32,
    best: Quick,
}

impl Sighting {
    fn is_hit(&self) -> bool {
        self.best.score >= HIT
    }
}

pub struct Located<'a> {
    pub map: &'a Map,
    pub placement: Placement,
    pub hits: usize,
    pub visible: usize,
    pub method: &'static str,
    /// Mission icons as first seen.
    found: Vec<Sighting>,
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
                let found = quick_pass(img, data, map, placement, area, 1);
                hits += found.iter().filter(|s| s.is_hit()).count();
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
                        .for_each(|s| (s.best.dx, s.best.dy) = (s.best.dx / k, s.best.dy / k));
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
            );
            (k, r.iter().map(|s| s.best.score).sum::<f32>() / r.len().max(3) as f32)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

/// Average size of the icons seen, relative to the middle of the bank's range.
fn mean_size(found: &[Sighting]) -> Option<f32> {
    let hits: Vec<f32> = found
        .iter()
        .filter(|s| s.is_hit())
        .map(|s| SIZES[s.best.size] as f32)
        .collect();
    (!hits.is_empty()).then(|| hits.iter().sum::<f32>() / hits.len() as f32 / MIDDLE_SIZE)
}

/// Best rough match at each visible location, or at one in `every`.
fn quick_pass(img: &RgbImage, data: &Data, map: &Map, p: Placement, area: bool, every: usize) -> Vec<Sighting> {
    let wanted: Vec<_> = map.locations.iter().filter(|l| l.area == area).step_by(every).collect();
    wanted
        .into_par_iter()
        .filter_map(|l| {
            let field = Field::read(img, map, l, p)?;
            Some(Sighting {
                x: l.x,
                y: l.y,
                best: quick(&field, data, Detail::Rough)[0].1,
            })
        })
        .collect()
}

/// Nudge the transform so that the icons found line up exactly.
fn refine<'a>(img: &RgbImage, data: &Data, mut at: Located<'a>) -> Located<'a> {
    let p = at.placement;
    let unit = p.mission_step(at.map);
    let pairs: Vec<PointPair> = at
        .found
        .iter()
        .filter(|s| s.is_hit())
        .map(|s| PointPair {
            pixel: p.t.to_pixel(s.x + 0.5 + s.best.dx * unit, s.y + 0.5 + s.best.dy * unit),
            view: (s.x + 0.5, s.y + 0.5),
        })
        .collect();
    if pairs.len() < 4 {
        return at;
    }
    let refined = Placement { t: fit(&pairs), ..p };
    // Already lined up to within a pixel or so: nothing to gain.
    let shift = pairs.iter().map(|&PointPair { pixel: (x, y), .. }| {
        let (a, b) = (p.t.to_view(x, y), refined.t.to_view(x, y));
        (a.0 - b.0).hypot(a.1 - b.1)
    });
    if shift.fold(0.0, f32::max) < 1.5 * unit {
        return at;
    }
    let score = |p| {
        quick_pass(img, data, at.map, p, false, 1)
            .iter()
            .map(|s| s.best.score)
            .sum::<f32>()
    };
    if score(refined) > score(p) {
        at.placement = refined;
    }
    at
}
