//! Reading square patches straight from the original screenshot, at any scale.

use image::RgbImage;

/// Maps screenshot pixels to reference map space: `view = scale * pixel + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub scale: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Transform {
    pub fn to_pixel(self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.tx) / self.scale, (y - self.ty) / self.scale)
    }
    pub fn to_view(self, x: f32, y: f32) -> (f32, f32) {
        (x * self.scale + self.tx, y * self.scale + self.ty)
    }
}

/// Resample the square centred on (`cx`, `cy`) to `n` x `n` RGB with an antialiased bicubic filter.
/// Pixels outside the screenshot repeat its edge.
pub fn patch(img: &RgbImage, cx: f32, cy: f32, half: f32, n: usize) -> Vec<[f32; 3]> {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let xs = kernel(cx - half, 2.0 * half / n as f32, n);
    let ys = kernel(cy - half, 2.0 * half / n as f32, n);
    let (y0, y1) = (ys[0].0, ys[n - 1].0 + ys[n - 1].1.len() as i32);
    let raw = img.as_raw();
    let rows: Vec<[f32; 3]> = (y0..y1)
        .flat_map(|y| {
            let row = (y.clamp(0, h - 1) * w) as usize * 3;
            xs.iter().map(move |(x0, k)| {
                let mut c = [0f32; 3];
                for (i, k) in k.iter().enumerate() {
                    let p = row + (x0 + i as i32).clamp(0, w - 1) as usize * 3;
                    for (c, &v) in c.iter_mut().zip(&raw[p..p + 3]) {
                        *c += k * f32::from(v);
                    }
                }
                c
            })
        })
        .collect();
    let mut out = Vec::with_capacity(n * n);
    for (start, k) in &ys {
        for x in 0..n {
            let mut c = [0f32; 3];
            for (i, k) in k.iter().enumerate() {
                let p = rows[((start - y0) as usize + i) * n + x];
                (0..3).for_each(|j| c[j] += k * p[j]);
            }
            out.push(c.map(|v| v.clamp(0.0, 255.0)));
        }
    }
    out
}

fn kernel(start: f32, step: f32, n: usize) -> Vec<(i32, Vec<f32>)> {
    let stretch = step.max(1.0);
    (0..n)
        .map(|i| {
            let centre = start + (i as f32 + 0.5) * step;
            let first = (centre - 2.0 * stretch).floor() as i32;
            let last = (centre + 2.0 * stretch).ceil() as i32;
            let mut k: Vec<f32> = (first..last)
                .map(|p| cubic((p as f32 + 0.5 - centre) / stretch))
                .collect();
            let sum: f32 = k.iter().sum();
            k.iter_mut().for_each(|v| *v /= sum);
            (first, k)
        })
        .collect()
}

fn cubic(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

/// The two colours icons are drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    White,
    Green,
}

impl Channel {
    /// In index order.
    pub const ALL: [Self; 2] = [Self::White, Self::Green];

    /// How much of this colour a pixel has.
    pub fn level(self, rgb: [f32; 3]) -> f32 {
        match self {
            Self::White => whiteness(rgb),
            Self::Green => greenness(rgb, false),
        }
    }
}

/// How white a pixel is.
pub fn whiteness([r, g, b]: [f32; 3]) -> f32 {
    r.min(g).min(b)
}

/// How much greener than its surroundings a pixel is.
pub fn greenness([r, g, b]: [f32; 3], suppress_cyan: bool) -> f32 {
    let c = g - 0.72 * r - 0.28 * b - 12.0;
    if suppress_cyan {
        c.min(2.0 * (g - b))
    } else {
        c
    }
}

/// The interface always contains pure white, so a screenshot whose brightest pixels are grey was
/// taken with a dark display setting. Returns a brightened copy in that case.
pub fn normalize_brightness(img: &RgbImage) -> Option<RgbImage> {
    let mut histogram = [0usize; 256];
    let mut total = 0;
    for p in img.as_raw().chunks_exact(3).step_by(7) {
        histogram[p[0].min(p[1]).min(p[2]) as usize] += 1;
        total += 1;
    }
    let mut above = 0;
    let white = (0..256).rev().find(|&v| {
        above += histogram[v];
        above * 2000 > total
    })?;
    if !(60..220).contains(&white) {
        return None;
    }
    let gain = 245.0 / white as f32;
    let table: Vec<u8> = (0..256).map(|v| (v as f32 * gain).min(255.0) as u8).collect();
    let mut out = img.clone();
    out.iter_mut().for_each(|v| *v = table[*v as usize]);
    Some(out)
}
