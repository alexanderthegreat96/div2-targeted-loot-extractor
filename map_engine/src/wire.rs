//! The `ScanResult` wire shape the Go API consumes, and the mapping onto it.
//!
//! The Go `internal/scanner` client and `internal/loot` store expect the JSON
//! the old Python sidecar emitted, so we reproduce that shape here rather than
//! change the Go side. Fields the store and frontend never read (`matrix`,
//! `dimensions`) are dropped; Go simply leaves them at their zero value.
//!
//! Status strings are the ones the frontend and store already key off:
//! `confident -> "candidate"`, `review -> "review"`, `unknown -> "unknown"`,
//! `empty -> "empty"`. The store treats `candidate` with no warnings as
//! confirmed loot, everything else as a suggestion.

use crate::reading::{Candidate, Reading, Status};
use crate::sha256::sha256_hex;
use crate::{Report, Warning};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Serialize)]
pub struct ScanResult {
    pub map: String,
    #[serde(rename = "imageHash")]
    pub image_hash: String,
    /// Keyed by in-game map marker.
    pub results: HashMap<String, LocationResult>,
    #[serde(rename = "elapsedMs")]
    pub elapsed_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct LocationResult {
    pub location: String,
    pub status: &'static str,
    pub score: f32,
    pub margin: f32,
    pub top: Vec<IconMatch>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Serialize)]
pub struct IconMatch {
    pub item_id: String,
    pub name: String,
    pub group: String,
    /// URL the browser fetches the icon from, served out of the crate's `icons/`.
    pub asset: String,
    pub score: f32,
}

impl IconMatch {
    fn from_candidate(c: &Candidate) -> Self {
        Self {
            asset: format!("/assets/{}/{}.png", c.group, c.id),
            item_id: c.id.clone(),
            name: c.name.clone(),
            group: c.group.clone(),
            score: c.score,
        }
    }
}

impl LocationResult {
    fn from_reading(r: &Reading) -> Self {
        let suggestions = || r.candidates.iter().map(IconMatch::from_candidate).collect();
        let (status, top): (&'static str, Vec<IconMatch>) = match r.status {
            Status::Confident => ("candidate", suggestions()),
            Status::Review => ("review", suggestions()),
            Status::Unknown => ("unknown", suggestions()),
            // Nothing is shown here: no suggestion to offer.
            Status::Empty => ("empty", Vec::new()),
        };
        Self {
            location: r.location.clone(),
            status,
            score: r.candidates.first().map_or(0.0, |c| c.score),
            margin: r.margin,
            top,
            warnings: r.warnings.clone(),
        }
    }
}

impl ScanResult {
    pub fn from_report(report: &Report, image: &[u8]) -> Self {
        let results = report
            .locations
            .iter()
            .map(|r| (r.id.clone(), LocationResult::from_reading(r)))
            .collect();
        Self {
            map: report.map.clone(),
            image_hash: sha256_hex(image),
            results,
            elapsed_ms: report.elapsed_ms.round() as i64,
        }
    }
}
