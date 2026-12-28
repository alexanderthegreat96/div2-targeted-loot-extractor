//! Identifying the loot icon at one known location, and deciding how much to trust the answer.

use crate::data::{halve, Limit};
use crate::data::{Data, Item, Location, Map, Rule, COARSE, COARSE_FIELD, FIELD, SIDE, SIZES};
use crate::lock::LockFinder;
use crate::math::{dot, normalize, percentile, Weighted};
use crate::sample::{greenness, patch, whiteness, Transform};
use crate::warning::Warning;
use image::RgbImage;
use serde::Serialize;

/// How many shortlisted icons get compared at full resolution.
const SHORTLIST: usize = 8;

/// Where the map sits in the screenshot, and how large its icons are drawn.
/// Icon size is separate because the game does not tie it to the map scale.
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub t: Transform,
    pub mission: f32,
    pub district: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Safe to use as is.
    Confident,
    /// Probably right, but something makes it doubtful. See `warnings`.
    Review,
    /// No reliable reading.
    Unknown,
    /// No loot icon is shown here.
    Empty,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub group: String,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reading {
    pub id: String,
    pub location: String,
    pub kind: String,
    pub status: Status,
    /// Set only when the status is `confident`.
    pub loot: Option<Candidate>,
    /// Best guesses, strongest first.
    pub candidates: Vec<Candidate>,
    pub margin: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

/// One location's pixels, reduced to a white and a green channel.
pub struct Field {
    channels: [Vec<f32>; 2],
    /// Pixel weights when something overlaps the icon.
    weight: Option<Vec<f32>>,
    strength: [f32; 2],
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

impl Field {
    pub fn read(img: &RgbImage, map: &Map, loc: &Location, p: Placement) -> Option<Self> {
        let (cx, cy) = p.t.to_pixel(loc.x + 0.5, loc.y + 0.5);
        if cx < 0.0 || cy < 0.0 || cx >= img.width() as f32 || cy >= img.height() as f32 {
            return None;
        }
        // Size of one patch pixel in map space.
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

    /// Half-resolution scores for every icon, best first. `detail` below 2 trades accuracy for
    /// speed by trying fewer sizes and positions.
    pub fn quick(&self, data: &Data, detail: u8) -> Vec<(usize, Quick)> {
        let ch = [halve(&self.channels[0], FIELD), halve(&self.channels[1], FIELD)];
        let weight = self.weight.as_ref().map(|w| halve(w, FIELD));
        let spots: Vec<_> = offsets(COARSE_FIELD, COARSE)
            .filter(|(x, y)| detail > 1 || (x + y) % 2 == 0)
            .collect();
        let sizes: &[usize] = if detail > 1 { &[0, 1, 2, 3, 4, 5, 6] } else { &[1, 3, 5] };
        // Skip a channel that holds nothing: usually only one of the two does.
        let windows = [0, 1].map(|c| {
            let used = if self.strength[c] < 0.05 { &[] } else { &spots[..] };
            used.iter()
                .map(|&o| Window::new(&ch[c], weight.as_deref(), COARSE_FIELD, o, COARSE))
                .collect::<Vec<_>>()
        });
        let mut out: Vec<(usize, Quick)> = (0..data.items.len())
            .map(|item| {
                let c = data.items[item].channel();
                let mut best = Quick::default();
                for (win, (dx, dy)) in windows[c].iter().zip(&spots) {
                    for &size in sizes {
                        let score = match win {
                            Window::Plain(w) => dot(w, data.coarse(item, size)),
                            Window::Masked(w) => w.corr(data.coarse_raw(item, size), data.coarse_sq(item, size)),
                        };
                        if score > best.score {
                            best = Quick {
                                score,
                                size,
                                dx: *dx as f32 * 2.0 - 4.0,
                                dy: *dy as f32 * 2.0 - 4.0,
                            };
                        }
                    }
                }
                best.score *= self.strength[c];
                (item, best)
            })
            .collect();
        out.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
        out
    }

    /// Full-resolution scores of the shortlisted icons, best first.
    fn precise(&self, data: &Data, items: &[usize]) -> Vec<(usize, Match)> {
        let windows = [0, 1].map(|c| {
            let used = items.iter().any(|&i| data.items[i].channel() == c);
            offsets(FIELD, SIDE)
                .filter(|_| used)
                .map(|o| {
                    (
                        o,
                        Window::new(&self.channels[c], self.weight.as_deref(), FIELD, o, SIDE),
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
                for (at, win) in &windows[c] {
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
                best.score *= self.strength[c];
                (item, best)
            })
            .collect();
        out.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
        out
    }
}

#[derive(Clone, Copy)]
struct Match {
    score: f32,
    size: usize,
    at: (usize, usize),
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

fn step(map: &Map, loc: &Location, p: Placement) -> f32 {
    if loc.area {
        map.district_unit * p.district / 36.0
    } else {
        map.mission_unit * p.mission / 36.0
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
            let x = loc.x + ((i % FIELD) as f32 - 23.5) * step;
            let y = loc.y + ((i / FIELD) as f32 - 23.5) * step;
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
                let (x, y) = ((i % FIELD) as f32 - 23.5, (i / FIELD) as f32 - 23.5);
                near.iter()
                    .map(|n| (((x - n.0).hypot(y - n.1) - 13.0) / 5.0).clamp(0.0, 1.0))
                    .product()
            })
            .collect()
    })
}

pub fn read_location(
    img: &RgbImage,
    data: &Data,
    locks: &LockFinder,
    map: &Map,
    loc: &Location,
    p: Placement,
) -> Reading {
    let mut out = Reading {
        id: loc.id.clone(),
        location: loc.name.clone(),
        kind: loc.kind.clone(),
        status: Status::Unknown,
        loot: None,
        candidates: Vec::new(),
        margin: 0.0,
        warnings: Vec::new(),
    };
    let Some(mut field) = Field::read(img, map, loc, p) else {
        out.warnings.push(Warning::OutsideScreenshot);
        return out;
    };
    let mut lock = None;
    if !loc.area {
        let (cx, cy) = p.t.to_pixel(loc.x + 0.5, loc.y + 0.5);
        lock = locks.find(img, cx, cy, step(map, loc, p) / p.t.scale);
        if let Some(l) = lock.as_ref().filter(|l| l.found) {
            let w = field.weight.get_or_insert_with(|| vec![1.0; FIELD * FIELD]);
            w.iter_mut()
                .zip(&l.hidden)
                .filter(|(_, h)| **h)
                .for_each(|(w, _)| *w = 0.0);
            field.measure(false);
        }
    }
    let shortlist: Vec<usize> = field.quick(data, 2).iter().take(SHORTLIST).map(|q| q.0).collect();
    let ranked = field.precise(data, &shortlist);

    if loc.shared {
        out.warnings.push(Warning::SharedSpot);
    }
    if let Some(l) = &lock {
        if !l.found {
            out.warnings.push(Warning::PossiblePadlock);
        } else {
            let (item, Match { size, at: (ox, oy), .. }) = ranked[0];
            let t = data.raw(item, size);
            let covered: f32 = (0..SIDE * SIDE)
                .filter(|i| l.hidden[(oy + i / SIDE) * FIELD + ox + i % SIDE])
                .map(|i| t[i])
                .sum();
            if covered > 0.25 * t.iter().sum::<f32>() {
                out.warnings.push(Warning::PadlockCoversIcon);
            }
        }
    }
    let score = |i: usize| (ranked[i].1.score.clamp(0.0, 1.0) * 1e4).round() / 1e4;
    let candidate = |i: usize| {
        let Item { id, name, group } = data.items[ranked[i].0].clone();
        Candidate {
            id,
            name,
            group,
            score: score(i),
        }
    };
    out.candidates = (0..3).map(candidate).collect();
    out.margin = ((score(0) - score(1)) * 1e4).round() / 1e4;
    let twins = data.similar.iter().any(|p| p.contains(&ranked[0].0));
    let rule = &data.rules[&out.candidates[0].group];
    let (status, doubts) = decide(rule, score(0), out.margin, loc.area, twins, &out.warnings);
    out.status = status;
    out.warnings.extend(doubts);
    if out.status == Status::Unknown && field.strength.iter().all(|&s| s < 0.5) {
        out.status = Status::Empty;
        out.warnings.clear();
    }
    if out.status == Status::Confident {
        out.loot = Some(out.candidates[0].clone());
    }
    out
}

/// Turn a score and its lead over the runner-up into a verdict, with the reasons to doubt it.
/// `earlier` holds the warnings raised before matching; they count towards the verdict too.
fn decide(
    rule: &Rule,
    score: f32,
    margin: f32,
    faded: bool,
    twins: bool,
    earlier: &[Warning],
) -> (Status, Vec<Warning>) {
    const EPS: f32 = 1e-5;
    let (mut least, mut gap) = (rule.score, rule.margin);
    if let (Some(s), Some(m)) = (rule.strong_score, rule.strong_margin) {
        if score + EPS >= s {
            gap = m;
        }
    }
    // A clear leader may score lower, as long as its lead makes up for it.
    let fallback = rule.clear.or(if faded { rule.faded } else { None });
    if let Some(Limit { score: s, margin: m }) = fallback {
        if score + EPS >= s && score < least && margin + EPS >= m {
            (least, gap) = (s, m);
        }
    }
    let mut warnings = Vec::new();
    let weak = score + EPS < least;
    if weak {
        warnings.push(Warning::WeakMatch);
    }
    if margin + EPS < gap {
        warnings.push(Warning::CloseRunnerUp);
    }
    if twins {
        warnings.push(Warning::NearIdenticalTwin);
    }
    let doubtful = earlier.iter().chain(&warnings).any(|w| w.casts_doubt());
    let status = match (weak, doubtful) {
        (true, _) => Status::Unknown,
        (false, true) => Status::Review,
        (false, false) => Status::Confident,
    };
    (status, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(group: &str, score: f32, margin: f32, faded: bool) -> Status {
        decide(&Data::load().rules[group], score, margin, faded, false, &[]).0
    }

    #[test]
    fn doubts_turn_a_good_match_into_a_review() {
        let data = Data::load();
        let verdict = |twins, earlier: &[Warning]| decide(&data.rules["brandsets"], 0.95, 0.3, false, twins, earlier);
        assert_eq!(verdict(false, &[]), (Status::Confident, vec![]));
        assert_eq!(verdict(true, &[]), (Status::Review, vec![Warning::NearIdenticalTwin]));
        assert_eq!(verdict(false, &[Warning::PossiblePadlock]), (Status::Review, vec![]));
    }

    #[test]
    fn thresholds_match_the_original_engine() {
        use Status::*;
        for (group, score, margin, faded, want) in [
            ("brandsets", 0.62, 0.12, false, Confident),
            ("brandsets", 0.62, 0.1199, false, Unknown),
            ("brandsets", 0.6199, 0.12, false, Unknown),
            ("brandsets", 0.74, 0.08, false, Confident),
            ("brandsets", 0.74, 0.0799, false, Review),
            ("weapons", 0.92, 0.03, false, Confident),
            ("weapons", 0.92, 0.0299, false, Review),
            ("weapons", 0.72, 0.10, false, Unknown),
            ("weapons", 0.72, 0.10, true, Confident),
            ("gear", 0.73, 0.20, true, Unknown),
        ] {
            assert_eq!(
                verdict(group, score, margin, faded),
                want,
                "{group} {score} {margin} {faded}"
            );
        }
    }
}
