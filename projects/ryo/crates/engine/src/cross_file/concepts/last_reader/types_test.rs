//! Unit tests for `ReaderTracker` and `WorkScope`.

use super::types::{ReaderTracker, RepeatEligibility, WorkScope};
use crate::scan::types::BindingPlace;

use ryo_table::table::types::Count;

#[test]
fn work_scope_reports_may_repeat_only_above_one() {
    let mut tracker = ReaderTracker::default();
    let scope = WorkScope {
        binding: BindingPlace(Count::from(0_usize)),
        inventory: Count::from(0_usize),
        files: Count::from(0_usize),
    };
    assert_eq!(
        RepeatEligibility::from((&tracker, scope)),
        RepeatEligibility::Single
    );
    let _prev = tracker.scope_repeats.insert(scope, Count::from(1_usize));
    assert_eq!(
        RepeatEligibility::from((&tracker, scope)),
        RepeatEligibility::Single
    );
    let _prev2 = tracker.scope_repeats.insert(scope, Count::from(2_usize));
    assert_eq!(
        RepeatEligibility::from((&tracker, scope)),
        RepeatEligibility::Repeated
    );
}
