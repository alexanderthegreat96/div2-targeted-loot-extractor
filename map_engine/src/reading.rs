//! What a scan says about one location.

use crate::warning::Warning;
use serde::Serialize;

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
