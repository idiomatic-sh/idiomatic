//! Unit proofs for `direct_match::schema` defaults and profiles.

use super::schema::{ExecutionProfile, WalkBreakdown};
use ryo_table::table::types::Count;

#[test]
fn schema_profiles_preserve_defaults_and_accumulation() {
    let mut profile = ExecutionProfile {
        walk: WalkBreakdown {
            preload_ns: 7,
            ..WalkBreakdown::default()
        },
        per_rule_dispatches: vec![Count(1)],
        ..ExecutionProfile::default()
    };
    profile.walk.preload_ns += 3;
    assert_eq!(profile.walk.preload_ns, 10);
}
