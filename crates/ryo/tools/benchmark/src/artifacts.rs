//! Verified artifacts and point counts read from one capture.
use crate::{case::OracleChecks, error::ReplayError, operation::OperationId};
use std::{borrow::Borrow, collections::BTreeMap, fmt, path::PathBuf};

#[derive(Debug)]
/// Verified bytes, identities and independent expectations for one capture.
pub(crate) struct Artifacts {
    /// Point expectations in manifest order.
    pub points: Vec<RecordedPoint>,
    /// Logical operation counts keyed by case identity.
    pub operations: BTreeMap<RecordedOperation, Calls>,
    /// Verified artifact bytes keyed by their relative paths.
    pub files: BTreeMap<PathBuf, VerifiedArtifactBytes>,
    /// Input paths in manifest order.
    pub inputs: Vec<PathBuf>,
    /// SHA-256 of the manifest bytes.
    pub digest: CaptureManifestDigest,
}

#[derive(Debug)]
/// The independent reference observation for a named point.
pub(crate) struct RecordedPoint {
    /// Case that should emit this point.
    pub operation: RecordedOperation,
    /// Stable point name in the production program.
    pub name: RecordedName,
    /// The observed call, input and output counts.
    pub counts: PointCounts,
}

#[derive(Debug, Default, PartialEq, Eq)]
/// Counts reported at a single instrumentation point.
pub(crate) struct PointCounts {
    /// Number of completed calls.
    pub calls: Calls,
    /// Inclusive totals for the names supplied by the producer.
    pub named: BTreeMap<RecordedName, ObservationAmount>,
    /// Occurrences of each named outcome at this point.
    pub outcomes: BTreeMap<RecordedName, Calls>,
}

/// Quantity assigned to a caller-defined logical counter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ObservationAmount(u64);

impl From<u64> for ObservationAmount {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<ObservationAmount> for u64 {
    fn from(value: ObservationAmount) -> Self {
        value.0
    }
}

impl fmt::Display for ObservationAmount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Stable case identity read from a capture manifest.
#[derive(Debug, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct RecordedOperation(pub String);

impl Borrow<str> for RecordedOperation {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// Recorded point identity, borrowed from instrumentation or owned by a loaded capture.
#[derive(Clone, Debug, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct RecordedName(pub std::borrow::Cow<'static, str>);

impl fmt::Display for RecordedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Number of observed calls or logical operations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Calls(pub u64);

impl fmt::Display for Calls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Bytes that passed the digest check for a declared artifact.
#[derive(Debug)]
pub(crate) struct VerifiedArtifactBytes(pub Vec<u8>);

/// Hexadecimal SHA-256 of the capture manifest.
#[derive(Debug)]
pub(crate) struct CaptureManifestDigest(pub String);

impl fmt::Display for CaptureManifestDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Artifacts {
    /// Look up the operation count when this capture includes one.
    pub(crate) fn declared_count(&self, operation: OperationId) -> Option<Calls> {
        self.operations.get(<&str>::from(operation)).copied()
    }

    /// Compare the complete observed point inventory with the reference.
    pub(crate) fn point_checks(
        &self,
        operation: OperationId,
        actual: &BTreeMap<&RecordedName, &PointCounts>,
    ) -> OracleChecks {
        let operation: &str = operation.into();
        let mut checks = OracleChecks::default();
        let mut expected = BTreeMap::new();
        for record in self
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
        for (name, reference) in &expected {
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
                Some(reference.calls),
                observed.map(|value| value.calls),
            );
            compare_names(
                &mut checks,
                &format!("{point}.count"),
                &reference.named,
                observed.map(|value| &value.named),
            );
            compare_names(
                &mut checks,
                &format!("{point}.outcome"),
                &reference.outcomes,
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
}

fn compare_names<T: Copy + fmt::Display + PartialEq>(
    checks: &mut OracleChecks,
    prefix: &str,
    expected: &BTreeMap<RecordedName, T>,
    actual: Option<&BTreeMap<RecordedName, T>>,
) {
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

fn compare<T: fmt::Display + PartialEq>(
    checks: &mut OracleChecks,
    name: String,
    expected: Option<T>,
    actual: Option<T>,
) {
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

/// Input values retained from the reference's single index-build event.
pub(crate) struct IndexArguments {
    /// Production point.
    pub point: RecordedName,
    /// Completed calls.
    pub calls: Calls,
    /// Number of rows entering the operation.
    pub rows_in: ObservationAmount,
    /// Number of rows returned.
    pub rows_out: ObservationAmount,
}
