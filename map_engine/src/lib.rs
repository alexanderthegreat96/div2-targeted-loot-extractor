//! Reads the targeted loot from a Division 2 map screenshot.
//!
//! ```no_run
//! let scanner = map_engine::Scanner::new();
//! let shot = image::open("map.png").unwrap().to_rgb8();
//! for r in scanner.scan(&shot, None).unwrap().locations {
//!     println!("{}: {:?}", r.location, r.loot.map(|l| l.name));
//! }
//! ```

mod bank;
mod data;
mod field;
mod layout;
mod locate;
mod lock;
mod matcher;
mod math;
mod reading;
mod sample;
mod score;
mod shapes;
mod verdict;
mod warning;

#[cfg(feature = "serve")]
mod config;
#[cfg(feature = "serve")]
pub mod server;
#[cfg(feature = "serve")]
mod sha256;
#[cfg(feature = "serve")]
mod wire;

#[cfg(feature = "serve")]
pub use config::ServerConfig;
pub use reading::{Candidate, Reading, Status};
pub use warning::Warning;

use image::RgbImage;
use rayon::prelude::*;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub map: String,
    pub name: String,
    /// How the map was found: `default view` or `pattern search`.
    pub method: &'static str,
    /// Map scale relative to the default view, 1.0 being fully zoomed out.
    pub zoom: f32,
    pub elapsed_ms: f32,
    pub locations: Vec<Reading>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    TooSmall,
    UnknownMap,
    MapNotFound,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooSmall => "the screenshot is too small: at least 720 lines are needed",
            Self::UnknownMap => concat!("unknown map id: use ", env!("MAP_IDS")),
            Self::MapNotFound => "no map found: open the full map with Targeted Loot shown",
        })
    }
}

impl std::error::Error for ScanError {}

pub struct Scanner {
    data: data::Data,
    locks: lock::LockFinder,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}

impl Scanner {
    pub fn new() -> Self {
        let data = data::Data::load();
        Self {
            locks: lock::LockFinder::new(&data),
            data,
        }
    }

    /// The maps that can be recognised.
    pub fn map_ids(&self) -> impl Iterator<Item = &str> {
        self.data.maps.iter().map(|m| m.id.as_str())
    }

    /// Scan a screenshot. `map` restricts the search to one map id; `None` detects it.
    pub fn scan(&self, img: &RgbImage, map: Option<&str>) -> Result<Report, ScanError> {
        let start = std::time::Instant::now();
        if img.width().min(img.height()) < 700 {
            return Err(ScanError::TooSmall);
        }
        if map.is_some_and(|id| self.map_ids().all(|m| m != id)) {
            return Err(ScanError::UnknownMap);
        }
        let brighter = sample::normalize_brightness(img);
        let img = brighter.as_ref().unwrap_or(img);
        let at = locate::locate(img, &self.data, map).ok_or(ScanError::MapNotFound)?;
        let locations = at
            .map
            .locations
            .par_iter()
            .map(|loc| score::read_location(img, &self.data, &self.locks, at.map, loc, at.placement))
            .collect();
        Ok(Report {
            map: at.map.id.clone(),
            name: at.map.name.clone(),
            method: at.method,
            zoom: data::VIEW_H / img.height() as f32 / at.placement.t.scale,
            elapsed_ms: start.elapsed().as_secs_f32() * 1e3,
            locations,
        })
    }
}
