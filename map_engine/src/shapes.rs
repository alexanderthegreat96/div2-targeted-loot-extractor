//! Finding icon-like shapes anywhere on screen, without knowing where the map is.

use crate::data::{Data, TIGHT};
use crate::math::{dot, normalize};
use crate::sample::{patch, Channel};
use image::RgbImage;
use rayon::prelude::*;

/// Gaps to bridge within one icon, in reduced pixels: glyphs often consist of separate parts.
const GAPS: [usize; 3] = [1, 2, 4];
/// Correlation with the closest icon at which a blob counts as a shape.
const ICON_LIKE: f32 = 0.62;
const MAX_SHAPES: usize = 60;

/// Something on screen that looks like a loot icon.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    pub x: f32,
    pub y: f32,
    pub score: f32,
}

/// The screenshot reduced by a whole factor.
struct Reduced {
    pixels: Vec<[f32; 3]>,
    w: usize,
    h: usize,
    factor: usize,
}

/// The most icon-like shapes, best first.
pub fn find_shapes(img: &RgbImage, data: &Data) -> Vec<Shape> {
    let small = reduce(img);
    let jobs: Vec<(Channel, usize)> = Channel::ALL
        .into_iter()
        .flat_map(|c| GAPS.map(|gap| (c, gap)))
        .collect();
    let shapes = jobs
        .into_par_iter()
        .flat_map_iter(|(channel, gap)| shapes_in(img, data, &small, channel, gap))
        .collect();
    strongest(shapes, img.height() as f32 * 0.008)
}

/// Average down to roughly 720 lines, whatever the input is.
fn reduce(img: &RgbImage) -> Reduced {
    let f = (img.height() as f32 / 720.0).round().max(1.0) as usize;
    let (w, h) = (img.width() as usize / f, img.height() as usize / f);
    let raw = img.as_raw();
    let stride = img.width() as usize * 3;
    let pixels = (0..h)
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
    Reduced {
        pixels,
        w,
        h,
        factor: f,
    }
}

fn shapes_in(img: &RgbImage, data: &Data, small: &Reduced, channel: Channel, gap: usize) -> Vec<Shape> {
    let (w, h, f) = (small.w, small.h, small.factor as f32);
    let v: Vec<f32> = small.pixels.iter().map(|&c| channel.level(c)).collect();
    let contrast = match channel {
        Channel::White => 60.0,
        Channel::Green => 45.0,
    };
    blobs(&bright(&v, w, h, contrast), w, h, gap)
        .into_iter()
        .filter_map(|[x0, y0, x1, y1]| {
            let (bw, bh) = ((x1 - x0) as f32, (y1 - y0) as f32);
            let side = bw.max(bh);
            if side < 9.0 || side > h as f32 * 0.2 || bw.min(bh) < side * 0.25 {
                return None;
            }
            let (x, y) = ((x0 + x1) as f32 / 2.0 * f, (y0 + y1) as f32 / 2.0 * f);
            let score = looks_like_icon(img, data, channel, x, y, side / 2.0 * f);
            (score > ICON_LIKE).then_some(Shape { x, y, score })
        })
        .collect()
}

/// Drop weaker shapes within `near` pixels of a stronger one, and keep the best of the rest.
fn strongest(mut shapes: Vec<Shape>, near: f32) -> Vec<Shape> {
    shapes.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Shape> = Vec::new();
    for s in shapes {
        if kept.len() < MAX_SHAPES && kept.iter().all(|k| (k.x - s.x).hypot(k.y - s.y) > near) {
            kept.push(s);
        }
    }
    kept
}

/// Correlation of a square patch with the closest icon, whatever its size.
fn looks_like_icon(img: &RgbImage, data: &Data, channel: Channel, x: f32, y: f32, half: f32) -> f32 {
    let mut v: Vec<f32> = patch(img, x, y, half, TIGHT)
        .into_iter()
        .map(|c| channel.level(c).max(0.0))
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
