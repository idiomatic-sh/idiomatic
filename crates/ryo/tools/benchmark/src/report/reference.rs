//! Translate each expected and observed point quantity into an independent requirement verdict.
use super::checks::OracleChecks;
use crate::{
    artifacts::{Artifacts, PointCounts, RecordedName},
    capture::Capture,
    error::ReplayError,
    operation::OperationId,
};
use std::{collections::BTreeMap, fmt};

/// Enumerate reference requirements for a sample that failed before its recording was available.
pub(crate) fn unavailable(capture: &Capture, operation: OperationId) -> OracleChecks {
    point_checks(capture.reference(), operation, &BTreeMap::new())
}
/// Compare the complete observed point inventory with the reference.
pub(crate) fn point_checks(
    reference: &Artifacts,
    operation: OperationId,
    actual: &BTreeMap<&RecordedName, &PointCounts>,
) -> OracleChecks {
    let operation: &str = operation.into();
    let mut checks = OracleChecks::default();
    let mut expected = BTreeMap::new();
    for record in reference
        .points
        .iter()
        .filter(|point| point.operation.0 == operation)
    {
        if expected.insert(&record.name, &record.counts).is_some() {
            checks.check(
                &format!("point.{}.declaration", record.name),
                Err(ReplayError::new("duplicate expected point")),
            );
        }
    }
    for (name, wanted) in &expected {
        let observed = actual.get(name).copied();
        let point = format!("point.{name}");
        compare(
            &mut checks,
            format!("{point}.present"),
            Some(true),
            observed.map(|_| true),
        );
        compare(
            &mut checks,
            format!("{point}.calls"),
            Some(wanted.calls),
            observed.map(|value| value.calls),
        );
        compare_names(
            &mut checks,
            &format!("{point}.count"),
            &wanted.named,
            observed.map(|value| &value.named),
        );
        compare_names(
            &mut checks,
            &format!("{point}.outcome"),
            &wanted.outcomes,
            observed.map(|value| &value.outcomes),
        );
    }
    for name in actual.keys().filter(|name| !expected.contains_key(**name)) {
        compare(
            &mut checks,
            format!("point.{name}.present"),
            None,
            Some(true),
        );
    }
    if expected.is_empty() && actual.is_empty() {
        checks.record("points".into(), Ok("no points expected or observed".into()));
    }
    checks
}

/// Compare every expected and unexpected name, including reported zeros.
fn compare_names<T>(
    checks: &mut OracleChecks,
    prefix: &str,
    expected: &BTreeMap<RecordedName, T>,
    actual: Option<&BTreeMap<RecordedName, T>>,
) where
    T: Copy + fmt::Display + PartialEq,
{
    for (name, quantity) in expected {
        compare(
            checks,
            format!("{prefix}.{name}"),
            Some(*quantity),
            actual.and_then(|map| map.get(name)).copied(),
        );
    }
    for (name, quantity) in actual
        .into_iter()
        .flatten()
        .filter(|(name, _)| !expected.contains_key(*name))
    {
        compare(checks, format!("{prefix}.{name}"), None, Some(*quantity));
    }
}

/// Compare presence and value without treating an omitted zero as an observed zero.
fn compare<T>(checks: &mut OracleChecks, name: String, expected: Option<T>, actual: Option<T>)
where
    T: fmt::Display + PartialEq,
{
    let passed = expected == actual;
    let show = |value: Option<T>| {
        value.map_or_else(|| "absent".to_owned(), |quantity| quantity.to_string())
    };
    let details = format!("expected={} observed={}", show(expected), show(actual));
    checks.record(
        name,
        if passed {
            Ok(details)
        } else {
            Err(ReplayError::new(details))
        },
    );
}
