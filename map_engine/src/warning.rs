//! Reasons to look twice at a reading.

use serde::{Serialize, Serializer};

/// Serialized as its message, which is what the Go API stores and the web UI shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Warning {
    OutsideScreenshot,
    /// The game draws a second activity's icon on top of this one.
    SharedSpot,
    PossiblePadlock,
    PadlockCoversIcon,
    WeakMatch,
    /// The runner-up scores nearly as well.
    CloseRunnerUp,
    /// Another icon looks almost the same.
    NearIdenticalTwin,
}

impl Warning {
    pub fn message(self) -> &'static str {
        match self {
            Self::OutsideScreenshot => "Outside the screenshot",
            Self::SharedSpot => "Two loot icons overlap here",
            Self::PossiblePadlock => "Possible padlock over the icon",
            Self::PadlockCoversIcon => "A padlock covers too much of the icon",
            Self::WeakMatch => "Weak match",
            Self::CloseRunnerUp => "Two icons fit almost equally well",
            Self::NearIdenticalTwin => "This icon has a near-identical twin",
        }
    }

    /// Whether this keeps a reading from being `confident`. There is no catch-all arm on purpose:
    /// every new warning has to decide.
    pub fn casts_doubt(self) -> bool {
        match self {
            Self::OutsideScreenshot
            | Self::SharedSpot
            | Self::PossiblePadlock
            | Self::PadlockCoversIcon
            | Self::WeakMatch
            | Self::CloseRunnerUp
            | Self::NearIdenticalTwin => true,
        }
    }
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl Serialize for Warning {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.message())
    }
}

#[cfg(test)]
mod tests {
    use super::Warning::*;

    #[test]
    fn messages_are_part_of_the_api() {
        let all = [
            OutsideScreenshot,
            SharedSpot,
            PossiblePadlock,
            PadlockCoversIcon,
            WeakMatch,
            CloseRunnerUp,
            NearIdenticalTwin,
        ];
        assert_eq!(
            serde_json::to_value(all).unwrap(),
            serde_json::json!([
                "Outside the screenshot",
                "Two loot icons overlap here",
                "Possible padlock over the icon",
                "A padlock covers too much of the icon",
                "Weak match",
                "Two icons fit almost equally well",
                "This icon has a near-identical twin",
            ])
        );
    }
}
