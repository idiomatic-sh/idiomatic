//! Select workloads, time the production path and check its independently captured results.
use crate::{
    arguments::{self, OutputMode, ReplayOptions},
    capture::Capture,
    case::{Preparation, ReplayCase},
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
    /// Reports invalid captures, unexpected point observations and case verification errors.
    pub fn run<C>(&mut self, manifest: impl AsRef<Path>) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit>,
    {
        let operation: &str = C::OPERATION.into();
        if self
            .options
            .selected
            .as_ref()
            .is_some_and(|selected| selected != operation)
        {
            return Ok(());
        }
        self.selection = Selection::Matched;
        if matches!(self.options.mode, OutputMode::List) {
            writeln!(self.output, "{operation}")?;
            return Ok(());
        }
        let capture = Capture::load(manifest.as_ref())?;
        for sample in 1..=self.options.samples.get() {
            let kit = RecordingKit::default();
            let Preparation {
                mut prepared,
                expected,
            } = C::prepare(&capture, kit.clone())?;
            kit.begin_sample();
            let start = collector::start();
            let actual = std::hint::black_box(C::run(&mut prepared));
            let elapsed = collector::elapsed(&start);
            C::verify(&expected, actual)?;
            let observed = kit.observations()?;
            observed.verify(&capture, C::OPERATION)?;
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
            for (outcome, count) in &observed.outcomes {
                writeln!(
                    self.output,
                    "OUTCOME\t{}\t{}\tcount={count}",
                    outcome.point, outcome.label
                )?;
            }
        }
        Ok(())
    }
    /// Reject a typo or an empty package suite.
    ///
    /// # Errors
    ///
    /// Reports that the selection matched no registered operation.
    pub fn finish(self) -> Result<(), ReplayError> {
        if matches!(self.selection, Selection::Unmatched) {
            Err(ReplayProblem::NoCases.into())
        } else {
            Ok(())
        }
    }
}
