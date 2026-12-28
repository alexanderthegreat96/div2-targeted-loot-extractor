//! The pixels around one location, with everything that is not its icon masked out.

use crate::data::{Location, Map, FIELD};
use crate::math::percentile;
use crate::sample::{greenness, patch, whiteness, Transform};
use image::RgbImage;

/// The patch pixels that `mission_unit` and `district_unit` in `maps.json` refer to.
const UNIT_PIXELS: f32 = 36.0;
/// The middle of a patch, in pixel indices.
const CENTRE: f32 = (FIELD as f32 - 1.0) / 2.0;

/// Where the map sits in the screenshot, and how large its icons are drawn.
/// Icon size is separate because the game does not tie it to the map scale.
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub t: Transform,
    pub mission: f32,
    pub district: f32,
}

impl Placement {
    /// Size of one patch pixel in map space, on a mission icon.
    pub fn mission_step(&self, map: &Map) -> f32 {
        map.mission_unit * self.mission / UNIT_PIXELS
    }
    /// The same on a zone icon.
    pub fn district_step(&self, map: &Map) -> f32 {
        map.district_unit * self.district / UNIT_PIXELS
    }
}

/// One location's pixels, reduced to a white and a green channel (indexed by `Channel`).
pub struct Field {
    pub channels: [Vec<f32>; 2],
    /// Pixel weights when something overlaps the icon.
    pub weight: Option<Vec<f32>>,
    /// How much each channel holds, 0 to 1.
    pub strength: [f32; 2],
}

impl Field {
    pub fn read(img: &RgbImage, map: &Map, loc: &Location, p: Placement) -> Option<Self> {
        let (cx, cy) = p.t.to_pixel(loc.x + 0.5, loc.y + 0.5);
        if cx < 0.0 || cy < 0.0 || cx >= img.width() as f32 || cy >= img.height() as f32 {
            return None;
        }
        let step = step(map, loc, p);
        let rgb = patch(img, cx, cy, FIELD as f32 / 2.0 * step / p.t.scale, FIELD);
        let light: Vec<f32> = rgb.iter().map(|&c| whiteness(c)).collect();
        let floor = percentile(light.clone(), 55.0) + 10.0;
        let channels = [
            light.iter().map(|v| (v - floor).clamp(0.0, 195.0)).collect(),
            rgb.iter().map(|&c| greenness(c, map.cyan).clamp(0.0, 180.0)).collect(),
        ];
        let weight = if loc.area {
            area_weight(img, map, loc, p, step)
        } else {
            neighbour_weight(map, loc, step)
        };
        let mut field = Self {
            channels,
            weight,
            strength: [0.0; 2],
        };
        field.measure(loc.area);
        Some(field)
    }

    /// Ignore the pixels marked in `hidden` (FIELD x FIELD), on a mission icon.
    pub fn hide(&mut self, hidden: &[bool]) {
        let w = self.weight.get_or_insert_with(|| vec![1.0; FIELD * FIELD]);
        w.iter_mut()
            .zip(hidden)
            .filter(|(_, h)| **h)
            .for_each(|(w, _)| *w = 0.0);
        self.measure(false);
    }

    /// Faint patches cannot hold a real icon, however well the shape correlates.
    fn measure(&mut self, area: bool) {
        let full = if area { 28.0 } else { 75.0 };
        for (s, ch) in self.strength.iter_mut().zip(&self.channels) {
            let inner = (0..FIELD * FIELD).filter(|&i| {
                let (x, y) = (i % FIELD, i / FIELD);
                (5..FIELD - 5).contains(&x)
                    && (5..FIELD - 5).contains(&y)
                    && self.weight.as_ref().is_none_or(|w| w[i] > 0.0)
            });
            *s = (percentile(inner.map(|i| ch[i]).collect(), 96.0) / full).clamp(0.0, 1.0);
        }
    }
}

/// Size of one patch pixel in map space.
pub fn step(map: &Map, loc: &Location, p: Placement) -> f32 {
    if loc.area {
        p.district_step(map)
    } else {
        p.mission_step(map)
    }
}

/// Cut mission icons (and the countdown bar) out of a zone icon's patch.
fn area_weight(img: &RgbImage, map: &Map, loc: &Location, p: Placement, step: f32) -> Option<Vec<f32>> {
    // The bar belongs to the HUD: it is centred on the screen, not attached to the map.
    let (w, h) = (img.width() as f32, img.height() as f32);
    let hud = h.min(w * 9.0 / 16.0) / 1152.0;
    let (l, t) = p.t.to_view(w / 2.0 - 274.0 * hud, h - 180.0 * hud);
    let (r, b) = p.t.to_view(w / 2.0 + 274.0 * hud, h - 136.0 * hud);
    let radius = map.obstacle_radius * p.mission;
    let reach = FIELD as f32 / 2.0 * step + radius;
    let near: Vec<&Location> = map
        .locations
        .iter()
        .filter(|o| !o.area && (o.x - loc.x).abs() < reach && (o.y - loc.y).abs() < reach)
        .collect();
    let mut any = false;
    let weight = (0..FIELD * FIELD)
        .map(|i| {
            let x = loc.x + ((i % FIELD) as f32 - CENTRE) * step;
            let y = loc.y + ((i / FIELD) as f32 - CENTRE) * step;
            let bar = map.countdown && (l..=r).contains(&x) && (t..b).contains(&y);
            let cut = bar
                || near
                    .iter()
                    .any(|o| (x - o.x).powi(2) + (y - o.y).powi(2) < radius * radius);
            any |= cut;
            if cut {
                0.0
            } else {
                1.0
            }
        })
        .collect();
    any.then_some(weight)
}

/// Fade out other mission icons that sit right next to this one.
fn neighbour_weight(map: &Map, loc: &Location, step: f32) -> Option<Vec<f32>> {
    let near: Vec<(f32, f32)> = map
        .locations
        .iter()
        .filter(|o| !o.area && o.id != loc.id)
        .map(|o| ((o.x - loc.x) / step, (o.y - loc.y) / step))
        .filter(|(x, y)| x.hypot(*y) < 34.0)
        .collect();
    (!near.is_empty()).then(|| {
        (0..FIELD * FIELD)
            .map(|i| {
                let (x, y) = ((i % FIELD) as f32 - CENTRE, (i / FIELD) as f32 - CENTRE);
                near.iter()
                    .map(|n| (((x - n.0).hypot(y - n.1) - 13.0) / 5.0).clamp(0.0, 1.0))
                    .product()
            })
            .collect()
    })
}
