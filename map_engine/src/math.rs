//! Small numeric kernels. `dot` is the hot loop of the whole program.

#[inline(always)]
fn dot_generic(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0f32; 16];
    let (ca, cb) = (a.chunks_exact(16), b.chunks_exact(16));
    let tail: f32 = ca.remainder().iter().zip(cb.remainder()).map(|(x, y)| x * y).sum();
    for (x, y) in ca.zip(cb) {
        for i in 0..16 {
            acc[i] += x[i] * y[i];
        }
    }
    acc.iter().sum::<f32>() + tail
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn dot_avx2(a: &[f32], b: &[f32]) -> f32 {
    dot_generic(a, b)
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        // SAFETY: the required CPU features were checked on the line above.
        return unsafe { dot_avx2(a, b) };
    }
    dot_generic(a, b)
}

/// Mean-centre and scale to unit length, so that `dot` gives a correlation.
pub fn normalize(v: &mut [f32]) {
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    v.iter_mut().for_each(|x| *x -= mean);
    let norm = dot(v, v).sqrt().max(1e-6);
    v.iter_mut().for_each(|x| *x /= norm);
}

/// Linear-interpolated percentile (same definition as numpy's default).
pub fn percentile(mut v: Vec<f32>, p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let pos = p / 100.0 * (v.len() - 1) as f32;
    let i = pos.floor() as usize;
    let (_, &mut lo, rest) = v.select_nth_unstable_by(i, f32::total_cmp);
    let hi = rest.iter().copied().min_by(f32::total_cmp).unwrap_or(lo);
    lo + (hi - lo) * (pos - i as f32)
}

/// A patch prepared for repeated correlation under a per-pixel weight.
pub struct Weighted {
    w: Vec<f32>,
    /// Weighted, zero-mean and unit-length, so `dot` with a raw template gives the covariance.
    unit: Vec<f32>,
    n: f32,
}

impl Weighted {
    pub fn new(a: &[f32], w: Vec<f32>) -> Self {
        let n = w.iter().sum::<f32>().max(1.0);
        let mean = dot(a, &w) / n;
        let var: f32 = a.iter().zip(&w).map(|(a, w)| w * (a - mean) * (a - mean)).sum();
        let k = if var > 1e-3 { 1.0 / var.sqrt() } else { 0.0 };
        Self {
            unit: a.iter().zip(&w).map(|(a, w)| w * (a - mean) * k).collect(),
            w,
            n,
        }
    }

    /// Correlation with a template, given the template and its element-wise square.
    pub fn corr(&self, t: &[f32], squared: &[f32]) -> f32 {
        let s = dot(&self.w, t);
        let var = dot(&self.w, squared) - s * s / self.n;
        if var > 1.0 {
            dot(&self.unit, t) / var.sqrt()
        } else {
            0.0
        }
    }
}
