//! Select workloads, time the production path and check its independently captured results.
use crate::{
    arguments::{self, CaseSelection, OutputMode, ReplayOptions},
    capture::Capture,
    case::{OracleChecks, Preparation, ReplayCase},
    collector,
    error::{ReplayError, ReplayProblem},
    recording::RecordingKit,
};
use std::{
    io::{self, Write},
    path::Path,
};

#[derive(Debug)]
/// Whether any registered case matched the requested selection.
enum Selection {
    /// No matching case encountered yet.
    Unmatched,
    /// At least one matching case was encountered.
    Matched,
}

/// Case selection and collection for one package bench target.
#[derive(Debug)]
pub struct ReplaySuite<W = io::Stdout> {
    /// Destination of list entries and completed samples.
    output: W,
    /// Decoded command-line selection and sampling options.
    options: ReplayOptions,
    /// Records whether the command matched a registered workload.
    selection: Selection,
    /// Unmet requirements across all selected operations and samples.
    failures: Vec<String>,
}

impl<W: Write> ReplaySuite<W> {
    /// Read Cargo's bench arguments and report to the supplied output.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn from_env(output: W) -> Result<Self, ReplayError> {
        Self::from_args(std::env::args_os().skip(1), output)
    }

    /// Parse the given replay options and collect the report into the chosen output.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn from_args(
        args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>,
        output: W,
    ) -> Result<Self, ReplayError> {
        Ok(Self {
            output,
            options: arguments::parse_os(args)?,
            selection: Selection::Unmatched,
            failures: Vec::new(),
        })
    }
    /// Restore, run and check every selected sample.
    ///
    /// A case implemented for an unrelated kit cannot be registered.
    ///
    /// ```compile_fail,E0277
    /// use ryo_replay::{ReplayCase, ReplayError, Suite};
    /// struct Unwired;
    /// fn register<C: ReplayCase<Unwired>>(suite: &mut Suite, path: &std::path::Path) -> Result<(), ReplayError> {
    ///     suite.run::<C>(path)
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns immediately if writing the report fails. Capture and case failures are reported
    /// individually and returned together by `finish`.
    pub fn run<C>(&mut self, manifest: impl AsRef<Path>) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit>,
    {
        let operation: &str = C::OPERATION.into();
        if matches!(&self.options.selected, CaseSelection::Named(name) if name.0 != operation) {
            return Ok(());
        }
        self.selection = Selection::Matched;
        if matches!(self.options.mode, OutputMode::List) {
            writeln!(self.output, "{operation}")?;
            return Ok(());
        }
        let capture = match Capture::load(manifest.as_ref()) {
            Ok(capture) => capture,
            Err(error) => {
                self.decision(operation, "capture", Err(error), "case")?;
                self.decision(
                    operation,
                    "verification",
                    Err(ReplayError::new("blocked by invalid capture")),
                    "case",
                )?;
                return Ok(());
            }
        };
        self.decision(
            operation,
            "capture",
            Ok(format!("digest={}", capture.reference().digest)),
            "case",
        )?;
        for sample in 1..=self.options.samples.get() {
            self.sample::<C>(&capture, &format!("sample={sample}"), sample)?;
        }
        Ok(())
    }

    fn sample<C: ReplayCase<RecordingKit>>(
        &mut self,
        capture: &Capture,
        context: &str,
        sample: usize,
    ) -> Result<(), ReplayError> {
        let operation: &str = C::OPERATION.into();
        let kit = RecordingKit::for_replay();
        let restored =
            guarded(|| C::prepare(capture, kit.clone())).and_then(std::convert::identity);
        for (reference, checks) in kit.take_audits() {
            self.decisions(
                operation,
                &format!("prepare.{}.", <&str>::from(reference)),
                checks,
                context,
            )?;
        }
        let Preparation {
            mut prepared,
            expected,
        } = match restored {
            Ok(preparation) => preparation,
            Err(error) => {
                self.decision(operation, "prepare", Err(error), context)?;
                return self.blocked::<C>(capture, context, "prepare");
            }
        };
        self.decision(operation, "prepare", Ok("restored".into()), context)?;
        kit.begin_sample();
        let state = &mut prepared;
        let completed = guarded(move || collector::sample(|| std::hint::black_box(C::run(state))));
        let observed_run = match completed {
            Ok(completed) => completed,
            Err(error) => {
                self.decision(operation, "run", Err(error), context)?;
                return self.blocked::<C>(capture, context, "run");
            }
        };
        self.decision(operation, "run", Ok("completed".into()), context)?;
        let elapsed = observed_run.elapsed;
        let mut checks = OracleChecks::default();
        let verified = guarded(|| C::verify(&expected, observed_run.output, &mut checks));
        if let Err(error) = verified {
            checks.check("execution", Err(error));
        }
        self.decisions(operation, "oracle.", checks, context)?;
        let observed = match kit.observations() {
            Ok(observed) => observed,
            Err(error) => {
                self.decision(operation, "recording", Err(error), context)?;
                return self.blocked_points::<C>(capture, context, "recording");
            }
        };
        self.decisions(
            operation,
            "",
            observed.checks(capture, C::OPERATION),
            context,
        )?;
        if let Some(count) = capture.reference().declared_count(C::OPERATION) {
            writeln!(self.output, "OPERATIONS\t{operation}\tcount={count}")?;
        }
        writeln!(
            self.output,
            "REPLAY\t{operation}\tsample={sample}\tcapture={}\twall_ns={}\tthread_cpu_ns={}",
            capture.reference().digest,
            elapsed.wall.as_nanos(),
            elapsed.cpu.as_nanos()
        )?;
        for (point, totals) in observed
            .points
            .iter()
            .filter(|(_, totals)| totals.counts.calls.0 != 0)
        {
            write!(self.output, "POINT\t{point}\tcalls={}", totals.counts.calls)?;
            for (name, value) in &totals.counts.named {
                write!(self.output, "\t{name}={value}")?;
            }
            writeln!(
                self.output,
                "\twall_ns={}\tthread_cpu_ns={}",
                totals.wall.as_nanos(),
                totals.cpu.as_nanos()
            )?;
        }
        for (point, observation) in &observed.points {
            for (outcome, count) in &observation.counts.outcomes {
                writeln!(self.output, "OUTCOME\t{point}\t{outcome}\tcount={count}")?;
            }
        }
        Ok(())
    }

    fn blocked<C: ReplayCase<RecordingKit>>(
        &mut self,
        capture: &Capture,
        context: &str,
        stage: &str,
    ) -> Result<(), ReplayError> {
        self.decision(
            C::OPERATION.into(),
            "oracle",
            Err(ReplayError::new(format!("blocked by {stage}"))),
            context,
        )?;
        self.blocked_points::<C>(capture, context, stage)
    }

    fn blocked_points<C: ReplayCase<RecordingKit>>(
        &mut self,
        capture: &Capture,
        context: &str,
        stage: &str,
    ) -> Result<(), ReplayError> {
        let declared = capture
            .reference()
            .point_checks(C::OPERATION, &std::collections::BTreeMap::new());
        for row in declared.rows {
            self.decision(
                C::OPERATION.into(),
                &row.name,
                Err(ReplayError::new(format!("blocked by {stage}"))),
                context,
            )?;
        }
        Ok(())
    }

    fn decisions(
        &mut self,
        operation: &str,
        prefix: &str,
        checks: OracleChecks,
        context: &str,
    ) -> Result<(), ReplayError> {
        if checks.rows.is_empty() {
            return self.decision(
                operation,
                prefix.trim_end_matches('.'),
                Err(ReplayError::new("no oracle expectations were recorded")),
                context,
            );
        }
        for row in checks.rows {
            self.decision(
                operation,
                &format!("{prefix}{}", row.name),
                row.result,
                context,
            )?;
        }
        Ok(())
    }

    fn decision(
        &mut self,
        operation: &str,
        requirement: &str,
        result: Result<String, ReplayError>,
        context: &str,
    ) -> Result<(), ReplayError> {
        let passed = result.is_ok();
        let detail = result.unwrap_or_else(|error| error.to_string());
        if !passed {
            self.failures
                .push(format!("{operation} {requirement} {context}: {detail}"));
        }
        write_check(
            &mut self.output,
            passed,
            operation,
            requirement,
            &format!("{context} {detail}"),
        )?;
        Ok(())
    }

    /// Reject an unmatched selection or unmet requirements across all executed cases.
    ///
    /// # Errors
    ///
    /// Includes the failed check count and first failure; the preceding report contains each verdict.
    pub fn finish(self) -> Result<(), ReplayError> {
        if matches!(self.selection, Selection::Unmatched) {
            Err(ReplayProblem::NoCases.into())
        } else if let Some(first) = self.failures.first() {
            Err(ReplayError::new(format!(
                "{} replay checks failed; first: {first}",
                self.failures.len()
            )))
        } else {
            Ok(())
        }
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

/// Convert a case's unwinding panic into a failed stage without swallowing report I/O.
fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, ReplayError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|payload| {
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("non-text panic");
        ReplayError::new(format!("panic: {message}"))
    })
}
