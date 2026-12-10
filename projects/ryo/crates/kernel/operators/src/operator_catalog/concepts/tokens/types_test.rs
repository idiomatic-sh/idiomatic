//! Verify source ordinal and regex reason conversions.
use super::types::{RegexReason, SourceOrdinal};

#[test]
fn round_trips_ordinal_and_regex_reason() {
    let ord = SourceOrdinal::from(3);
    assert_eq!(usize::from(ord), 3);
    let reason = RegexReason::from(String::from("bad"));
    assert_eq!(reason.as_ref(), "bad");
    assert_eq!(String::from(reason), "bad");
}
