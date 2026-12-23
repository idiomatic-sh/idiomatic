//! The spelling index uses both the first byte and length.
use super::schema::SpellingBucket;

#[test]
fn buckets_separate_common_prefixes_and_accept_empty_text() {
    let masks = ["", "(", ")", "?", "?.", "??"].map(|text| SpellingBucket::from(text.as_bytes()).0);
    assert!(masks.iter().all(|mask| mask.is_power_of_two()));
    assert_ne!(masks[1], masks[2]);
    assert_ne!(masks[3], masks[4]);
    assert_eq!(masks[4], masks[5]);
}
