//! Report comparisons of benchmark timings and recorded point quantities against a reference.
use super::checks::OracleChecks;
use crate::{
    artifacts::{Artifacts, PointCounts, RecordedName},
    capture::Capture,
    error::ReplayError,
    operation::OperationId,
};
use std::{collections::BTreeMap, fmt, io};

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

/// Metrics emitted per subject, in the order produced by the Divan parser.
pub(super) const MEASURES: [&str; 3] = ["ns-per-element", "ns-per-element-4n", "growth-percent"];

/// Emit the reference checks, including the growth-ratio gate conditional on slower 4N.
pub(super) fn performance(
    name: &str,
    initial: [(f64, f64); 3],
    confirmation: [(f64, f64); 3],
    output: &mut impl io::Write,
) -> io::Result<usize> {
    let mut regressions = 0;
    let mut slower_at_4n = false;
    let requirements = [
        "reference-at-N",
        "reference-at-4N",
        "reference-growth-with-slower-4N",
    ];
    for ((metric, requirement), ((before, current), (repeated, after))) in MEASURES
        .into_iter()
        .zip(requirements)
        .zip(initial.into_iter().zip(confirmation))
    {
        let (verdict, reason) = if current > before && after > repeated {
            if metric == "growth-percent" && !slower_at_4n {
                writeln!(
                    output,
                    "inconclusive {name} growth-percent: higher ratio without a confirmed slower 4N cost"
                )?;
                (
                    true,
                    "no confirmed regression: higher ratio without adverse 4N separation",
                )
            } else {
                writeln!(
                    output,
                    "regression {name} {metric}: both blocks separate adversely from reference"
                )?;
                regressions += 1;
                if metric == "ns-per-element-4n" {
                    slower_at_4n = true;
                }
                (false, "both blocks confirm a regression")
            }
        } else {
            (true, "no confirmed regression across both blocks")
        };
        super::checks::write_check(
            output,
            verdict,
            name,
            requirement,
            &format!(
                "{reason}; reference-max/candidate-min={before:.6}/{current:.6}, confirmation={repeated:.6}/{after:.6}"
            ),
        )?;
    }
    Ok(regressions)
}

/// Absolute scaling requirement of the package whose source is being measured.
#[derive(Clone, Copy)]
pub(crate) enum ScalingPolicy {
    /// The package has an approved per-operation percentage limit.
    Limit(u8),
    /// Publish the observed scaling and the status of the missing keyed budget.
    #[cfg(feature = "paired-inputs")]
    Unregistered,
}

/// Report the frozen comparison exit independently of an unregistered package budget.
pub(super) fn comparison_result(output: &mut impl io::Write, regressions: usize) -> io::Result<()> {
    writeln!(
        output,
        "reference comparison regressions={regressions} package-keyed-limits=unregistered"
    )?;
    if regressions == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{regressions} confirmed reference regressions"
        )))
    }
}

impl ScalingPolicy {
    /// Whether this package has only a comparison arm and no keyed budget.
    pub(super) fn unregistered(self) -> bool {
        match self {
            Self::Limit(_) => false,
            #[cfg(feature = "paired-inputs")]
            Self::Unregistered => true,
        }
    }

    /// Describe the approved limit or the scope of the unregistered observations.
    pub(super) fn write_header(self, output: &mut impl io::Write) -> io::Result<u8> {
        match self {
            #[cfg(feature = "paired-inputs")]
            Self::Unregistered => {
                writeln!(
                    output,
                    "Package keyed limits are unregistered. The reference comparison checks both sizes and growth. Candidate N-to-4N measurements are diagnostic."
                )?;
                Ok(0)
            }
            Self::Limit(percent) => {
                writeln!(
                    output,
                    "Absolute N-to-4N cost growth limit: {percent}% inclusive per operation, all 14 observations required. Reference comparisons use no margin."
                )?;
                Ok(percent)
            }
        }
    }
}

/// Retain both ranges as observations without claiming an unregistered numeric budget.
pub(super) fn unregistered(
    output: &mut impl io::Write,
    name: &str,
    (low, high): (f64, f64),
    (repeat_low, repeat_high): (f64, f64),
    nonpositive: u8,
) -> io::Result<()> {
    writeln!(
        output,
        "observed {name} cost-per-element-N-to-4N growth-percent=[{low:.6},{high:.6}] confirmation=[{repeat_low:.6},{repeat_high:.6}] nonpositive={nonpositive}/14"
    )?;
    writeln!(output, "BUDGET\tUNREGISTERED\t{name}\tpackage-keyed-limits")
}

/// Classify both independent blocks only for a package with an approved limit.
pub(super) fn absolute_status(initial: u8, confirmation: u8) -> (&'static str, bool, &'static str) {
    if initial == 7 && confirmation == 7 {
        (
            "observed",
            true,
            "all candidate growth observations meet the limit",
        )
    } else if initial == 0 && confirmation == 0 {
        (
            "miss",
            false,
            "target missed; all candidate growth observations exceed the limit",
        )
    } else {
        (
            "inconclusive",
            false,
            "inconclusive; candidate growth observations fall on both sides of the limit",
        )
    }
}
