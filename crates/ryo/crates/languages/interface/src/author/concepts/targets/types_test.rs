//! Unit tests for `ResolvedTarget` conversions.

use super::types::ResolvedTarget;

#[test]
fn resolved_target_round_trips_string_and_as_ref() {
    let target = ResolvedTarget::from("docs/guide.txt".to_owned());
    assert_eq!(target.as_ref(), "docs/guide.txt", "AsRef borrows target");
    let owned: String = target.into();
    assert_eq!(
        owned, "docs/guide.txt",
        "From<ResolvedTarget> recovers String"
    );
}
