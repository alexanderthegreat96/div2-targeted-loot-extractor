//! Reading the loot at one known location.

use crate::data::{Data, Item, Location, Map, FIELD, SIDE};
use crate::field::{step, Field, Placement};
use crate::lock::{Lock, LockFinder};
use crate::matcher::{precise, quick, Detail, Match};
use crate::reading::{Candidate, Reading, Status};
use crate::verdict::decide;
use crate::warning::Warning;
use image::RgbImage;

/// How many shortlisted icons get compared at full resolution.
const SHORTLIST: usize = 8;
/// How many guesses are reported.
const REPORTED: usize = 3;
/// Share of the icon a padlock may hide before the match means little.
const MAX_COVERED: f32 = 0.25;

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
    let lock = find_lock(img, locks, map, loc, p);
    if let Some(l) = lock.as_ref().filter(|l| l.found) {
        field.hide(&l.hidden);
    }
    let shortlist: Vec<usize> = quick(&field, data, Detail::Full)
        .iter()
        .take(SHORTLIST)
        .map(|q| q.0)
        .collect();
    let ranked = precise(&field, data, &shortlist);
    let best = ranked[0];

    if loc.shared {
        out.warnings.push(Warning::SharedSpot);
    }
    out.warnings.extend(lock.and_then(|l| lock_warning(data, &l, best)));
    out.candidates = ranked.iter().take(REPORTED).map(|m| candidate(data, m)).collect();
    out.margin = round(out.candidates[0].score - out.candidates[1].score);

    let twins = data.similar.iter().any(|p| p.contains(&best.0));
    let rule = &data.rules[&out.candidates[0].group];
    let (status, doubts) = decide(
        rule,
        out.candidates[0].score,
        out.margin,
        loc.area,
        twins,
        &out.warnings,
    );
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

/// Only missions can be locked, not zones.
fn find_lock(img: &RgbImage, locks: &LockFinder, map: &Map, loc: &Location, p: Placement) -> Option<Lock> {
    if loc.area {
        return None;
    }
    let (cx, cy) = p.t.to_pixel(loc.x + 0.5, loc.y + 0.5);
    locks.find(img, cx, cy, step(map, loc, p) / p.t.scale)
}

fn lock_warning(data: &Data, lock: &Lock, (item, best): (usize, Match)) -> Option<Warning> {
    if !lock.found {
        return Some(Warning::PossiblePadlock);
    }
    let (ox, oy) = best.at;
    let icon = data.raw(item, best.size);
    let covered: f32 = (0..SIDE * SIDE)
        .filter(|i| lock.hidden[(oy + i / SIDE) * FIELD + ox + i % SIDE])
        .map(|i| icon[i])
        .sum();
    (covered > MAX_COVERED * icon.iter().sum::<f32>()).then_some(Warning::PadlockCoversIcon)
}

fn candidate(data: &Data, (item, m): &(usize, Match)) -> Candidate {
    let Item { id, name, group } = data.items[*item].clone();
    Candidate {
        id,
        name,
        group,
        score: round(m.score.clamp(0.0, 1.0)),
    }
}

/// To four decimals.
fn round(v: f32) -> f32 {
    (v * 1e4).round() / 1e4
}
