//! Embedded reference data: map layouts, thresholds and the icon template bank.

pub use crate::bank::{SIDE, SIZES, TIGHT};
use crate::math::normalize;
use crate::sample::Channel;
use serde::Deserialize;
use std::collections::HashMap;

/// Reference map space. Any screenshot is mapped into this frame by a scale and an offset.
pub const VIEW_W: f32 = 2048.0;
pub const VIEW_H: f32 = 1152.0;

/// Templates are SIDE x SIDE and slide inside a FIELD x FIELD patch.
pub const FIELD: usize = 48;
/// Half-resolution versions, used to shortlist icons quickly.
pub const COARSE: usize = SIDE / 2;
pub const COARSE_FIELD: usize = FIELD / 2;

#[derive(Debug, Clone, Deserialize)]
pub struct Location {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub x: f32,
    pub y: f32,
    /// Large translucent zone icon, as opposed to a small solid mission icon.
    pub area: bool,
    /// The game draws a second activity's icon on top of this one.
    #[serde(default)]
    pub shared: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Map {
    pub id: String,
    pub name: String,
    /// Map units covered by `UNIT_PIXELS` patch pixels, on a mission and on a zone icon.
    pub mission_unit: f32,
    pub district_unit: f32,
    pub obstacle_radius: f32,
    /// Suppress cyan when reading the green channel.
    pub cyan: bool,
    pub countdown: bool,
    pub locations: Vec<Location>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Limit {
    pub score: f32,
    pub margin: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rule {
    pub score: f32,
    pub margin: f32,
    pub clear: Option<Limit>,
    pub faded: Option<Limit>,
    pub strong_score: Option<f32>,
    pub strong_margin: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub group: String,
}

impl Item {
    /// Gear sets are drawn in green, everything else in white.
    pub fn channel(&self) -> Channel {
        if self.group == "gearsets" {
            Channel::Green
        } else {
            Channel::White
        }
    }
}

#[derive(Deserialize)]
struct Meta {
    items: Vec<Item>,
    similar: Vec<[usize; 2]>,
}

#[derive(Deserialize)]
pub struct LockTemplate {
    pub w: usize,
    pub h: usize,
    pub template: Vec<f32>,
    pub mask: Vec<u8>,
}

pub struct Data {
    pub maps: Vec<Map>,
    pub rules: HashMap<String, Rule>,
    pub items: Vec<Item>,
    pub similar: Vec<[usize; 2]>,
    pub lock: LockTemplate,
    raw: Vec<f32>,
    norm: Vec<f32>,
    raw_sq: Vec<f32>,
    coarse_raw: Vec<f32>,
    coarse_sq: Vec<f32>,
    coarse: Vec<f32>,
    tight: Vec<f32>,
}

impl Data {
    pub fn load() -> Self {
        let meta: Meta = embedded(include_str!(concat!(env!("OUT_DIR"), "/items.json")));
        let bank: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bank.bin"));
        let tight: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tight.bin"));
        let raw: Vec<f32> = bank.iter().map(|&v| f32::from(v)).collect();
        let coarse_raw: Vec<f32> = raw.chunks_exact(SIDE * SIDE).flat_map(|t| halve(t, SIDE)).collect();
        let unit = |v: &[f32], len: usize| {
            let mut v = v.to_vec();
            v.chunks_exact_mut(len).for_each(normalize);
            v
        };
        let tight: Vec<f32> = tight.iter().map(|&v| f32::from(v)).collect();
        Self {
            maps: embedded(include_str!("../data/maps.json")),
            rules: embedded(include_str!("../data/rules.json")),
            lock: embedded(include_str!("../data/lock.json")),
            items: meta.items,
            similar: meta.similar,
            norm: unit(&raw, SIDE * SIDE),
            coarse: unit(&coarse_raw, COARSE * COARSE),
            tight: unit(&tight, TIGHT * TIGHT),
            raw_sq: raw.iter().map(|v| v * v).collect(),
            coarse_sq: coarse_raw.iter().map(|v| v * v).collect(),
            raw,
            coarse_raw,
        }
    }

    pub fn raw(&self, item: usize, size: usize) -> &[f32] {
        slot(&self.raw, item, size, SIDE)
    }
    pub fn raw_sq(&self, item: usize, size: usize) -> &[f32] {
        slot(&self.raw_sq, item, size, SIDE)
    }
    pub fn coarse_sq(&self, item: usize, size: usize) -> &[f32] {
        slot(&self.coarse_sq, item, size, COARSE)
    }
    pub fn norm(&self, item: usize, size: usize) -> &[f32] {
        slot(&self.norm, item, size, SIDE)
    }
    pub fn coarse_raw(&self, item: usize, size: usize) -> &[f32] {
        slot(&self.coarse_raw, item, size, COARSE)
    }
    pub fn coarse(&self, item: usize, size: usize) -> &[f32] {
        slot(&self.coarse, item, size, COARSE)
    }
    pub fn tight(&self, item: usize) -> &[f32] {
        &self.tight[item * TIGHT * TIGHT..][..TIGHT * TIGHT]
    }
}

fn slot(v: &[f32], item: usize, size: usize, side: usize) -> &[f32] {
    let len = side * side;
    &v[(item * SIZES.len() + size) * len..][..len]
}

fn embedded<T: serde::de::DeserializeOwned>(text: &str) -> T {
    serde_json::from_str(text).expect("embedded data is validated by the tests")
}

/// 2x2 average pooling of a square image.
pub fn halve(v: &[f32], side: usize) -> Vec<f32> {
    let half = side / 2;
    (0..half * half)
        .map(|i| {
            let p = i / half * 2 * side + i % half * 2;
            (v[p] + v[p + 1] + v[p + side] + v[p + side + 1]) / 4.0
        })
        .collect()
}
