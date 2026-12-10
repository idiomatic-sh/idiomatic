//! Check a historical operator observation before emitting its ledger receipt.
use std::fmt::Debug;

/// A value or refusal emitted by the destination operator for the original named input.
pub(crate) fn check<T>(origin: &str, label: &str, expected: &T, actual: &T)
where
    T: Debug + PartialEq,
{
    checked(
        origin,
        label,
        expected,
        actual,
        crate::test_dispatch::report_case,
    );
}

/// A historical receipt can be published only after the named expectation succeeds.
fn checked<T>(origin: &str, label: &str, expected: &T, actual: &T, publish: impl FnOnce(&str, &str))
where
    T: Debug + PartialEq,
{
    assert_eq!(actual, expected, "{origin}: {label}");
    publish(origin, label);
}

#[test]
fn historical_receipts_follow_the_assertion() {
    let mut emitted = Vec::new();
    for (label, expected, actual) in [
        ("value", Ok(19_u32), Ok(19_u32)),
        ("refusal", Err("missing input"), Err("missing input")),
        ("wrong-value", Ok(20_u32), Ok(19_u32)),
        ("wrong-refusal", Err("other"), Err("missing input")),
    ] {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            checked(
                "harness control",
                label,
                &expected,
                &actual,
                |source, name| {
                    assert_eq!(source, "harness control");
                    emitted.push(name.to_owned());
                },
            );
        }));
        assert_eq!(result.is_ok(), expected == actual);
    }
    assert_eq!(emitted, ["value", "refusal"]);
}
