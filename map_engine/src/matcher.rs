//! Comparing a location's pixels to every icon: a quick half-resolution pass to make a shortlist,
//! then a precise one over that.

use crate::data::{halve, Data, COARSE, COARSE_FIELD, FIELD, SIDE, SIZES};
use crate::field::Field;
use crate::math::{dot, normalize, Weighted};
use crate::sample::Channel;

/// The offset at which a template sits in the middle of the patch.
const CENTRED: f32 = ((FIELD - SIDE) / 2) as f32;

/// How thorough the quick pass is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// Fewer sizes and positions. Enough to tell whether an icon is there.
    Rough,
    Full,
}

/// Result of the quick pass: best icon, its score and where in the patch it was.
#[derive(Debug, Clone, Copy, Default)]
pub struct Quick {
    pub score: f32,
    pub size: usize,
    /// Offset of the icon from the expected centre, in patch pixels.
    pub dx: f32,
    pub dy: f32,
}

/// Result of the precise pass: the best score of one icon, at which size and offset.
#[derive(Clone, Copy)]
pub struct Match {
    pub score: f32,
    pub size: usize,
    pub at: (usize, usize),
}

/// Half-resolution scores for every icon, best first.
pub fn quick(field: &Field, data: &Data, detail: Detail) -> Vec<(usize, Quick)> {
    let ch = field.channels.each_ref().map(|c| halve(c, FIELD));
    let weight = field.weight.as_ref().map(|w| halve(w, FIELD));
    let spots: Vec<_> = offsets(COARSE_FIELD, COARSE)
        .filter(|(x, y)| detail == Detail::Full || (x + y) % 2 == 0)
        .collect();
    let sizes: Vec<usize> = match detail {
        Detail::Full => (0..SIZES.len()).collect(),
        Detail::Rough => (1..SIZES.len()).step_by(2).collect(),
    };
    // Skip a channel that holds nothing: usually only one of the two does.
    let windows = Channel::ALL.map(|c| {
        let used = if field.strength[c as usize] < 0.05 {
            &[]
        } else {
            &spots[..]
        };
        used.iter()
            .map(|&o| Window::new(&ch[c as usize], weight.as_deref(), COARSE_FIELD, o, COARSE))
            .collect::<Vec<_>>()
    });
    let mut out: Vec<(usize, Quick)> = (0..data.items.len())
        .map(|item| {
            let c = data.items[item].channel();
            let mut best = Quick::default();
            for (win, (dx, dy)) in windows[c as usize].iter().zip(&spots) {
                for &size in &sizes {
                    let score = match win {
                        Window::Plain(w) => dot(w, data.coarse(item, size)),
                        Window::Masked(w) => w.corr(data.coarse_raw(item, size), data.coarse_sq(item, size)),
                    };
                    if score > best.score {
                        best = Quick {
                            score,
                            size,
                            dx: *dx as f32 * 2.0 - CENTRED,
                            dy: *dy as f32 * 2.0 - CENTRED,
                        };
                    }
                }
            }
            best.score *= field.strength[c as usize];
            (item, best)
        })
        .collect();
    out.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    out
}

/// Full-resolution scores of the shortlisted icons, best first.
pub fn precise(field: &Field, data: &Data, items: &[usize]) -> Vec<(usize, Match)> {
    let windows = Channel::ALL.map(|c| {
        let used = items.iter().any(|&i| data.items[i].channel() == c);
        offsets(FIELD, SIDE)
            .filter(|_| used)
            .map(|o| {
                (
                    o,
                    Window::new(&field.channels[c as usize], field.weight.as_deref(), FIELD, o, SIDE),
                )
            })
            .collect::<Vec<_>>()
    });
    let mut out: Vec<(usize, Match)> = items
        .iter()
        .map(|&item| {
            let c = data.items[item].channel();
            let mut best = Match {
                score: -1.0,
                size: 0,
                at: (0, 0),
            };
            for (at, win) in &windows[c as usize] {
                for size in 0..SIZES.len() {
                    let score = match win {
                        Window::Plain(w) => dot(w, data.norm(item, size)),
                        Window::Masked(w) => w.corr(data.raw(item, size), data.raw_sq(item, size)),
                    };
                    if score > best.score {
                        best = Match { score, size, at: *at };
                    }
                }
            }
            best.score *= field.strength[c as usize];
            (item, best)
        })
        .collect();
    out.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    out
}

enum Window {
    Plain(Vec<f32>),
    Masked(Weighted),
}

impl Window {
    fn new(v: &[f32], weight: Option<&[f32]>, field: usize, at: (usize, usize), side: usize) -> Self {
        let mut win = window(v, field, at, side);
        match weight {
            Some(w) => Self::Masked(Weighted::new(&win, window(w, field, at, side))),
            None => {
                normalize(&mut win);
                Self::Plain(win)
            }
        }
    }
}

fn offsets(field: usize, side: usize) -> impl Iterator<Item = (usize, usize)> {
    let n = field - side + 1;
    (0..n * n).map(move |i| (i % n, i / n))
}

fn window(v: &[f32], field: usize, (x, y): (usize, usize), side: usize) -> Vec<f32> {
    (0..side)
        .flat_map(|r| &v[(y + r) * field + x..][..side])
        .copied()
        .collect()
}
