//! Tests for pattern memo types.

use super::types::{PatternKey, PatternMatch, PatternText, PatternValidity};
use ryo_operators::compare::types::LiteralText;

#[test]
fn pattern_key_distinguishes_regex_and_globs() {
    let regex_key = PatternKey::Regex(PatternText(Box::from("alpha*")));
    let glob_key = PatternKey::Globs(vec![LiteralText::from(String::from("alpha*"))].into());
    assert_ne!(
        regex_key, glob_key,
        "regex and glob keys with the same text must not collide"
    );
    assert_ne!(
        PatternMatch::Matches,
        PatternMatch::Unknown,
        "pattern match states must be distinct"
    );
    assert_ne!(
        PatternValidity::Valid,
        PatternValidity::Refused,
        "pattern validity states must be distinct"
    );
}
