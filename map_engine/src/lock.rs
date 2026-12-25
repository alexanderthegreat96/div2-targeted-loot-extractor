//! The white padlock drawn over locked missions. Its pixels are ignored when reading the loot.

use crate::data::{Data, FIELD};
use crate::math::dot;
use crate::sample::{patch, whiteness};
use image::RgbImage;

const GRID: usize = 64;
const FOUND: f32 = 0.80;
const DOUBT: f32 = 0.70;
const CONTRAST: f32 = 50.0;

pub struct Lock {
    pub found: bool,
    /// FIELD x FIELD, true where the padlock hides the icon.
    pub hidden: Vec<bool>,
}

struct Variant {
    w: usize,
    h: usize,
    /// Zero-mean, unit-length template; zero outside the mask.
    unit: Vec<f32>,
    mask: Vec<f32>,
    white: Vec<bool>,
}

pub struct LockFinder(Vec<Variant>);

impl LockFinder {
    pub fn new(data: &Data) -> Self {
        let l = &data.lock;
        let mask: Vec<f32> = l.mask.iter().map(|&m| f32::from(m)).collect();
        Self(
            (0..12)
                .map(|i| {
                    let scale = 0.84 + 0.04 * i as f32;
                    let (w, h) = (
                        (l.w as f32 * scale).round() as usize,
                        (l.h as f32 * scale).round() as usize,
                    );
                    let t = bilinear(&l.template, l.w, l.h, w, h);
                    let mask: Vec<f32> = bilinear(&mask, l.w, l.h, w, h)
                        .iter()
                        .map(|&v| f32::from(u8::from(v > 0.5)))
                        .collect();
                    let mean = dot(&t, &mask) / mask.iter().sum::<f32>();
                    let mut unit: Vec<f32> = t.iter().zip(&mask).map(|(t, m)| (t - mean) * m).collect();
                    let norm = dot(&unit, &unit).sqrt();
                    unit.iter_mut().for_each(|v| *v /= norm);
                    let white = t.iter().zip(&mask).map(|(&t, &m)| t > 150.0 && m > 0.0).collect();
                    Variant {
                        w,
                        h,
                        unit,
                        mask,
                        white,
                    }
                })
                .collect(),
        )
    }

    /// `step` is the size of one patch pixel in screenshot pixels.
    pub fn find(&self, img: &RgbImage, cx: f32, cy: f32, step: f32) -> Option<Lock> {
        let light: Vec<f32> = patch(img, cx, cy, GRID as f32 / 2.0 * step, GRID)
            .into_iter()
            .map(whiteness)
            .collect();
        // Padlocks are bright; most markers can be skipped right here.
        if light.iter().filter(|&&v| v > 150.0).count() < 20 {
            return None;
        }
        let mut best: Option<(f32, usize, usize, &Variant)> = None;
        for v in &self.0 {
            let n: f32 = v.mask.iter().sum();
            let range = |lo: i32, hi: i32, size: usize| {
                let base = GRID as i32 / 2 - size as i32 / 2;
                (base + lo).max(0) as usize..((base + hi) as usize).min(GRID - size + 1)
            };
            for y in range(-27, 3, v.h) {
                for x in range(-1, 28, v.w) {
                    let (mut s, mut ss, mut cov) = (0.0, 0.0, 0.0);
                    for r in 0..v.h {
                        let row = &light[(y + r) * GRID + x..][..v.w];
                        let k = r * v.w;
                        for ((p, m), u) in row.iter().zip(&v.mask[k..k + v.w]).zip(&v.unit[k..k + v.w]) {
                            s += p * m;
                            ss += p * p * m;
                            cov += p * u;
                        }
                    }
                    let var = ss - s * s / n;
                    if var < 25.0 * n {
                        continue;
                    }
                    let score = cov / var.sqrt();
                    if best.as_ref().is_none_or(|b| score > b.0) {
                        best = Some((score, x, y, v));
                    }
                }
            }
        }
        let (score, left, top, v) = best?;
        let mean = |want: bool| {
            let (mut sum, mut n) = (0.0, 0.0f32);
            for i in 0..v.w * v.h {
                if v.mask[i] > 0.0 && v.white[i] == want {
                    sum += light[(top + i / v.w) * GRID + left + i % v.w];
                    n += 1.0;
                }
            }
            sum / n.max(1.0)
        };
        let found = score >= FOUND && mean(true) - mean(false) >= CONTRAST;
        if !found && score < DOUBT {
            return None;
        }
        // Hide one extra pixel all around, for the soft edge.
        let edge = (GRID - FIELD) / 2;
        let mut hidden = vec![false; FIELD * FIELD];
        for i in (0..v.w * v.h).filter(|&i| found && v.mask[i] > 0.0) {
            let (x, y) = (left + i % v.w, top + i / v.w);
            for yy in y - y.min(1)..=y + 1 {
                for xx in x - x.min(1)..=x + 1 {
                    if (edge..edge + FIELD).contains(&xx) && (edge..edge + FIELD).contains(&yy) {
                        hidden[(yy - edge) * FIELD + xx - edge] = true;
                    }
                }
            }
        }
        Some(Lock { found, hidden })
    }
}

fn bilinear(src: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Vec<f32> {
    (0..nw * nh)
        .map(|i| {
            let fx = (((i % nw) as f32 + 0.5) * w as f32 / nw as f32 - 0.5).clamp(0.0, (w - 1) as f32);
            let fy = (((i / nw) as f32 + 0.5) * h as f32 / nh as f32 - 0.5).clamp(0.0, (h - 1) as f32);
            let (x, y) = (fx as usize, fy as usize);
            let (x1, y1) = ((x + 1).min(w - 1), (y + 1).min(h - 1));
            let (dx, dy) = (fx - x as f32, fy - y as f32);
            (src[y * w + x] * (1.0 - dx) + src[y * w + x1] * dx) * (1.0 - dy)
                + (src[y1 * w + x] * (1.0 - dx) + src[y1 * w + x1] * dx) * dy
        })
        .collect()
}
