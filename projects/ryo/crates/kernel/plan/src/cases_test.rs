//! Verify the shared domain helper against an independently known result.

#[test]
fn succeeds() {
    assert_eq!(
        crate::cases::count_enters(
            &[
                crate::cases::LogEvent::Enter("read".into()),
                crate::cases::LogEvent::Enter("write".into()),
                crate::cases::LogEvent::Enter("read".into()),
            ],
            "read",
        ),
        2
    );
    assert_eq!(crate::cases::count_enters(&[], "read"), 0);
}

#[path = "../tests/support/lower/fixtures.rs"]
pub(crate) mod lower_fixture;

/// Check that reading the rule through the selected parser keeps its authored slot.
#[test]
fn pack_fixture_preserves_the_supplied_ordinal() {
    for ordinal in [0_u32, 17] {
        let rule = lower_fixture::pack_rule(ordinal, "sample", crate::cases::ALPHA_ROOT_QUERY);
        assert_eq!(u32::from(rule.ordinal), ordinal);
        assert_eq!(rule.role, crate::lower::types::RuleRole::Emits);
    }
}
