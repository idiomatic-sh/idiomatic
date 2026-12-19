//! Encode independent replay and performance requirements for the public CHECK output.
use crate::{
    capture::{Capture, case_context, sample_context},
    error::ReplayError,
    operation::{CorpusName, OperationId},
};
use std::{
    fmt,
    io::{self, Write},
};
/// Independent correctness decisions for one replay sample.
#[derive(Debug, Default)]
pub struct OracleChecks {
    /// Keep every decision, including a failure following an earlier failure.
    rows: Vec<CheckResult>,
}
/// A named comparison with its observed verdict and explanation.
#[derive(Debug)]
struct CheckResult {
    /// Stable requirement within the operation.
    name: String,
    /// A success description or the reason for failure.
    result: Result<String, ReplayError>,
}
impl OracleChecks {
    /// Record one logical expectation. Each name must be nonempty and unique in this sample.
    pub fn check(&mut self, name: &str, result: Result<(), ReplayError>) {
        self.record(name.to_owned(), result.map(|()| String::from("matched")));
    }
    /// Keep structured reference comparisons, including expected and actual quantities.
    pub(crate) fn record(&mut self, name: String, result: Result<String, ReplayError>) {
        let result = if name.trim().is_empty() {
            Err(ReplayError::new("empty requirement name"))
        } else if self.rows.iter().any(|row| row.name == name) {
            Err(ReplayError::new(format!("duplicate requirement {name}")))
        } else {
            result
        };
        self.rows.push(CheckResult { name, result });
    }

    /// Verify that the case declared at least one requirement and all recorded checks passed.
    ///
    /// # Errors
    ///
    /// Includes the names and reasons of all unmet expectations.
    pub fn finish(&self) -> Result<(), ReplayError> {
        if self.rows.is_empty() {
            return Err(ReplayError::new("no oracle expectations were recorded"));
        }
        let errors: Vec<_> = self
            .rows
            .iter()
            .filter_map(|row| {
                row.result
                    .as_ref()
                    .err()
                    .map(|error| format!("{}: {error}", row.name))
            })
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ReplayError::new(errors.join("; ")))
        }
    }
    /// A challenge must run all original comparisons once. A missing or duplicate
    /// decision, a panic or a new error label is not evidence of a wrong answer.
    pub(crate) fn rejected_outputs(
        &self,
        expected: &crate::artifacts::ExpectedOutputs,
    ) -> Result<Vec<&str>, ReplayError> {
        let names = self
            .rows
            .iter()
            .map(|row| &row.name)
            .collect::<std::collections::BTreeSet<_>>();
        if names.len() != self.rows.len() || !names.into_iter().eq(&expected.0) {
            return Err(ReplayError::new(
                "challenge changed the named output contract",
            ));
        }
        Ok(self
            .rows
            .iter()
            .filter(|row| row.result.is_err())
            .map(|row| row.name.as_str())
            .collect())
    }

    /// A passing subset cannot replace the complete output contract of this capture.
    pub(crate) fn require_outputs(&mut self, expected: &crate::artifacts::ExpectedOutputs) {
        for name in &expected.0 {
            if !self.rows.iter().any(|row| row.name == *name) {
                self.check(
                    name,
                    Err(ReplayError::new(format!("missing expected output {name}"))),
                );
            }
        }
        for row in &mut self.rows {
            if row.result.is_ok() && !expected.0.contains(&row.name) {
                row.result = Err(ReplayError::new(format!("undeclared output {}", row.name)));
            }
        }
    }

    /// Preserve a recorder validation failure before addressing logical observations.
    pub(crate) fn recording_error(&mut self, error: ReplayError) {
        self.check("recording", Err(error));
    }
    /// Preserve independent oracle decisions made before a verifier unwound.
    pub(crate) fn verifier_error(&mut self, error: ReplayError) {
        self.check("execution", Err(error));
    }
}
/// Emit one five-column requirement row, keeping details on their own record.
pub(crate) fn write_check(
    output: &mut impl Write,
    passed: bool,
    operation: &str,
    requirement: &str,
    details: &str,
) -> io::Result<()> {
    let field = |text: &str| {
        text.replace('\\', "\\\\")
            .replace('\t', "\\t")
            .replace('\r', "\\r")
            .replace('\n', "\\n")
    };
    let status = if passed { "PASS" } else { "FAIL" };
    writeln!(
        output,
        "CHECK\t{status}\t{}\t{}\t{}",
        field(operation),
        field(requirement),
        field(details)
    )
}

/// Work stage that could prevent subsequent verification.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Stage {
    /// Restore the sample from the immutable capture.
    Prepare,
    /// Execute the measured production path.
    Run,
    /// Read the final instrumentation state.
    Recording,
}
impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Prepare => "prepare",
            Self::Run => "run",
            Self::Recording => "recording",
        })
    }
}

/// Sequential number of one fresh execution.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SampleNumber(pub usize);

/// Output writer and verdict across all selected cases.
#[derive(Debug)]
pub(crate) struct Transcript<W> {
    /// Shared destination for checks, IDs and measurements.
    output: W,
    /// Whether to write human-readable `CHECK` and `CHECK-SUMMARY` lines.
    emit: bool,
    /// Count every unmet requirement while retaining just its first diagnostic for the exit error.
    failed: usize,
    /// Successful decisions across the invocation.
    passed: usize,
    /// First failed requirement, including case and sample.
    first: Option<String>,
}

impl<W: Write> Transcript<W> {
    /// Destination of list entries and validated historical measurement records.
    pub(crate) fn writer(&mut self) -> &mut W {
        &mut self.output
    }
    /// Open a fresh report without writing anything in list mode.
    pub(crate) const fn new(output: W) -> Self {
        Self {
            output,
            emit: true,
            failed: 0,
            passed: 0,
            first: None,
        }
    }
    /// Open a report that tracks every verdict silently so stdout remains machine-readable JSON.
    pub(crate) const fn silent(output: W) -> Self {
        Self {
            output,
            emit: false,
            failed: 0,
            passed: 0,
            first: None,
        }
    }
    /// Write a verdict about the capture before restoring any samples.
    pub(crate) fn capture(
        &mut self,
        operation: OperationId,
        corpus: Option<CorpusName>,
        capture: &Result<Capture, ReplayError>,
        samples: std::num::NonZeroUsize,
    ) -> io::Result<()> {
        let ctx = case_context(corpus);
        match capture {
            Ok(value) => self.row(
                operation,
                "capture",
                &ctx,
                Ok(format!("digest={}", value.reference().digest)),
            ),
            Err(error) => {
                self.row(
                    operation,
                    "capture",
                    &ctx,
                    Err(ReplayError::new(error.to_string())),
                )?;
                for sample in 1..=samples.get() {
                    let context = sample_context(corpus, sample);
                    self.row(
                        operation,
                        "verification",
                        &context,
                        Err(ReplayError::new("blocked by invalid capture")),
                    )?;
                }
                Ok(())
            }
        }
    }
    /// Bind the operation and sample context once for all checks of this execution.
    pub(crate) fn sample(
        &mut self,
        operation: OperationId,
        corpus: Option<CorpusName>,
        number: SampleNumber,
    ) -> SampleChecks<'_, W> {
        let initial_failures = self.failed;
        SampleChecks {
            report: self,
            initial_failures,
            operation,
            context: sample_context(corpus, number.0),
        }
    }
    /// Emit each diagnostic before returning an aggregate exit verdict.
    pub(crate) fn finish(self) -> Result<(), ReplayError> {
        let _writer = self.into_writer_if_passed()?;
        Ok(())
    }
    /// Emit summary if enabled and return the underlying writer when every requirement passed.
    pub(crate) fn into_writer_if_passed(mut self) -> Result<W, ReplayError> {
        if self.emit {
            writeln!(
                self.output,
                "CHECK-SUMMARY\tpassed={}\tfailed={}",
                self.passed, self.failed
            )?;
        }
        match self.first {
            Some(first) => Err(ReplayError::new(format!(
                "{} replay checks failed; first: {first}",
                self.failed
            ))),
            None => Ok(self.output),
        }
    }
    /// Keep the total and write the structured row immediately, propagating output failures.
    fn row(
        &mut self,
        operation: OperationId,
        name: &str,
        context: &str,
        result: Result<String, ReplayError>,
    ) -> io::Result<()> {
        let operation = <&str>::from(operation);
        let passed = result.is_ok();
        let detail = result.unwrap_or_else(|error| error.to_string());
        if passed {
            self.passed += 1;
        } else {
            self.failed += 1;
            if self.first.is_none() {
                self.first = Some(format!("{operation} {name} {context}: {detail}"));
            }
        }
        if self.emit {
            write_check(
                &mut self.output,
                passed,
                operation,
                name,
                &format!("{context} {detail}"),
            )?;
        }
        Ok(())
    }
}

/// Reports one execution’s requirements under a stable operation and sample ID.
pub(crate) struct SampleChecks<'a, W> {
    /// Combined invocation report and output.
    report: &'a mut Transcript<W>,
    /// Name registered by the owning case.
    operation: OperationId,
    /// Number of failed requirements when this particular sample began.
    initial_failures: usize,
    /// Formatted sample number.
    context: String,
}

impl<W: Write> SampleChecks<'_, W> {
    /// Only a fully verified sample may contribute to the historical performance protocol.
    pub(crate) const fn verified(&self) -> bool {
        self.report.failed == self.initial_failures
    }
    /// Report a stage after it returns normally.
    pub(crate) fn completed(&mut self, stage: Stage) -> io::Result<()> {
        self.report.row(
            self.operation,
            &stage.to_string(),
            &self.context,
            Ok("completed".into()),
        )
    }
    /// Report each explicit preparation witness before the measured recorder resets.
    pub(crate) fn witness(
        &mut self,
        operation: OperationId,
        checks: OracleChecks,
    ) -> io::Result<()> {
        self.decisions(&format!("prepare.{}.", <&str>::from(operation)), checks)
    }
    /// Report every independent check of the operation's application output.
    pub(crate) fn oracle(&mut self, checks: OracleChecks) -> io::Result<()> {
        self.decisions("oracle.", checks)
    }
    /// Report the complete observed point, counter and outcome inventory.
    pub(crate) fn points(&mut self, checks: OracleChecks) -> io::Result<()> {
        self.decisions("", checks)
    }
    /// Explain why the parser, workload or recorder prevented dependent checks.
    pub(crate) fn failed(
        &mut self,
        stage: Stage,
        error: ReplayError,
        declared: OracleChecks,
    ) -> io::Result<()> {
        self.report.row(
            self.operation,
            &stage.to_string(),
            &self.context,
            Err(error),
        )?;
        let blocked = || Err(ReplayError::new(format!("blocked by {stage}")));
        if !matches!(stage, Stage::Recording) {
            self.report
                .row(self.operation, "oracle", &self.context, blocked())?;
        }
        for row in declared.rows {
            self.report
                .row(self.operation, &row.name, &self.context, blocked())?;
        }
        Ok(())
    }
    /// Apply the role prefix to each decision and reject an accidentally empty verifier.
    fn decisions(&mut self, prefix: &str, checks: OracleChecks) -> io::Result<()> {
        if checks.rows.is_empty() {
            return self.report.row(
                self.operation,
                prefix.trim_end_matches('.'),
                &self.context,
                Err(ReplayError::new("no oracle expectations were recorded")),
            );
        }
        for row in checks.rows {
            self.report.row(
                self.operation,
                &format!("{prefix}{}", row.name),
                &self.context,
                row.result,
            )?;
        }
        Ok(())
    }
}

/// Return the decimal order and significant digits of a scaled positive Divan median.
/// The input has already passed the finite-duration parser. Compare decimal orders
/// first, then digits, so different written units and exponents need no padding.
fn scaled_duration(cell: &str, factor: u128) -> io::Result<(i64, String)> {
    let mut parts = cell.split_whitespace();
    let number = parts
        .next()
        .ok_or_else(|| io::Error::other("missing Divan median"))?;
    let (_, unit) = duration_unit(parts.next())?;
    let (decimal, exponent) = number.split_once(['e', 'E']).unwrap_or((number, "0"));
    let power = exponent.parse::<i32>().map_err(io::Error::other)?;
    let digits = decimal.trim_start_matches('+').replace('.', "");
    let stripped = digits.trim_end_matches('0');
    let significant = stripped
        .trim_start_matches('0')
        .parse::<u128>()
        .map_err(|error| {
            io::Error::other(format!("unsupported Divan median precision: {error}"))
        })?;
    let scaled = significant
        .checked_mul(factor)
        .ok_or_else(|| io::Error::other("Divan median exceeds exact scaling precision"))?
        .to_string();
    let fraction = decimal
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let places = i32::try_from(fraction).map_err(io::Error::other)?;
    let zeroes = i32::try_from(digits.len() - stripped.len()).map_err(io::Error::other)?;
    let length = i32::try_from(scaled.len()).map_err(io::Error::other)?;
    let order = unit + i64::from(power) - i64::from(places) + i64::from(zeroes) + i64::from(length);
    Ok((order, scaled.trim_end_matches('0').to_owned()))
}

/// 4N cost per element is within 2% exactly when 25 × elapsed(4N) ≤ 102 × elapsed(N).
pub(super) fn within_two_percent(small: &str, large: &str) -> io::Result<bool> {
    Ok(scaled_duration(large, 25)? <= scaled_duration(small, 102)?)
}

/// Return both the existing nanosecond conversion and the exact base-ten exponent.
fn duration_unit(unit: Option<&str>) -> io::Result<(f64, i64)> {
    match unit {
        Some("ps") => Ok((0.001, -3)),
        Some("ns") => Ok((1.0, 0)),
        Some("µs") => Ok((1000.0, 3)),
        Some("ms") => Ok((1_000_000.0, 6)),
        Some("s") => Ok((1_000_000_000.0, 9)),
        _ => Err(io::Error::other("unknown Divan time unit")),
    }
}

/// Converts a finite positive Divan duration to nanoseconds.
pub(crate) fn nanoseconds(cell: &str) -> io::Result<f64> {
    let mut parts = cell.split_whitespace();
    let value = parts
        .next()
        .ok_or_else(|| io::Error::other("missing Divan median"))?
        .parse::<f64>()
        .map_err(io::Error::other)?;
    let (scale, _) = duration_unit(parts.next())?;
    let cost = value * scale;
    if cost.is_finite() && cost > 0.0_f64 && parts.next().is_none() {
        Ok(cost)
    } else {
        Err(io::Error::other("invalid Divan median"))
    }
}
