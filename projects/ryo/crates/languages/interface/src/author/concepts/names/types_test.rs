//! Unit tests for `NameStart` offset wrapper conversions.

use super::types::NameStart;
use ryo_table::table::types::Count;

#[test]
fn name_start_round_trips_count() {
    let start = NameStart::from_count(Count::from(17_usize));
    assert_eq!(
        start.as_count(),
        Count::from(17_usize),
        "as_count recovers the wrapped starting byte count"
    );
}
