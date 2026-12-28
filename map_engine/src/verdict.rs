//! Deciding how much to trust a match.

use crate::data::{Limit, Rule};
use crate::reading::Status;
use crate::warning::Warning;

/// Turn a score and its lead over the runner-up into a verdict, with the reasons to doubt it.
/// `earlier` holds the warnings raised before matching; they count towards the verdict too.
pub fn decide(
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
    use crate::data::Data;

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
