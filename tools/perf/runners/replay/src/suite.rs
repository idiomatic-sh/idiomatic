//! Select workloads, time the production path and check its independently captured results.
use crate::{
    arguments::{self, CaseSelection, OutputMode, ReplayOptions},
    capture::Capture,
    case::{Preparation, ReplayCase},
    collector,
    error::{ReplayError, ReplayProblem},
    operation::CorpusName,
    recording::{Observations, RecordingKit},
    report::checks::{OracleChecks, SampleNumber, Stage, Transcript},
};
use std::{
    any::TypeId,
    collections::BTreeMap,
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
    report: Transcript<W>,
    /// Decoded command-line selection and sampling options.
    options: ReplayOptions,
    /// Records whether the command matched a registered workload.
    selection: Selection,
    /// A selector has the same measured implementation for every capture.
    cases: BTreeMap<&'static str, TypeId>,
    /// Verified measurements buffered for Asymptote BMF JSON emission.
    bmf: crate::report::BmfCollector,
}

impl<W: Write> ReplaySuite<W> {
    /// Read Cargo's bench arguments (plus optional `RYO_REPLAY_FORMAT`) and report to the supplied output.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options or an invalid `RYO_REPLAY_FORMAT` value.
    pub fn from_env(output: W) -> Result<Self, ReplayError> {
        let mut options = arguments::parse_os(std::env::args_os().skip(1))?;
        arguments::apply_env_format(
            &mut options,
            std::env::var_os("RYO_REPLAY_FORMAT").as_deref(),
        )?;
        Ok(Self::with_options(options, output))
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
        Ok(Self::with_options(arguments::parse_os(args)?, output))
    }

    /// Construct a suite from validated options without inspecting the process environment.
    fn with_options(options: ReplayOptions, output: W) -> Self {
        let report = match options.mode {
            OutputMode::List | OutputMode::Sample | OutputMode::Audit => Transcript::new(output),
            OutputMode::Bmf => Transcript::silent(output),
        };
        Self {
            report,
            options,
            selection: Selection::Unmatched,
            cases: BTreeMap::new(),
            bmf: crate::report::BmfCollector::default(),
        }
    }
    /// Register a selected implementation and decide whether to sample it.
    fn should_sample<C, Input>(&mut self) -> Result<bool, ReplayError>
    where
        C: ReplayCase<RecordingKit, Input> + 'static,
        Input: 'static,
    {
        let operation: &str = C::OPERATION.into();
        if matches!(&self.options.selected, CaseSelection::Named(name) if name.0 != operation) {
            return Ok(false);
        }
        let case = TypeId::of::<(C, Input)>();
        if *self.cases.entry(operation).or_insert(case) != case {
            return Err(ReplayError::new(format!(
                "multiple replay implementations registered for {operation}"
            )));
        }
        self.selection = Selection::Matched;
        if matches!(self.options.mode, OutputMode::List) {
            writeln!(self.report.writer(), "{operation}")?;
            return Ok(false);
        }
        Ok(true)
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
        C: ReplayCase<RecordingKit> + 'static,
    {
        self.run_with::<C, _>(manifest, std::convert::identity)
    }

    /// Bind the selected service to a fresh recorder for every sample and audit.
    /// Construction and restoration both finish before the timing interval.
    /// Registration identifies a case by its case and input types. The input
    /// must own its dependencies or borrow static data. Reuse one binding
    /// across all captures of a given operation.
    ///
    /// # Errors
    ///
    /// Returns registration and reporting errors. See [`Self::run`].
    pub fn run_with<C, Input>(
        &mut self,
        manifest: impl AsRef<Path>,
        bind: impl Fn(RecordingKit) -> Input,
    ) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit, Input> + 'static,
        Input: 'static,
    {
        if !self.should_sample::<C, Input>()? {
            return Ok(());
        }
        self.execute_capture::<C, Input>(None, manifest.as_ref(), &bind)
    }

    /// Discover, restore, run and check every standard corpus declared in `corpora.toml` beneath
    /// `subject_dir`.
    ///
    /// Every standard corpus must supply a valid `case.toml` manifest under `subject_dir`.
    ///
    /// # Errors
    ///
    /// Returns immediately if any required corpus manifest is absent under `subject_dir`, or if
    /// writing the report fails. Individual capture and case failures are reported per corpus and
    /// returned together by `finish`.
    pub fn run_corpus_matrix<C>(&mut self, subject_dir: impl AsRef<Path>) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit> + 'static,
    {
        self.run_corpus_matrix_with::<C, _>(subject_dir, std::convert::identity)
    }

    /// Bind services outside each measured interval for the entire corpus.
    /// Audits use the same binding with an independent recording session.
    /// The input ownership and registration rules are those of [`Self::run_with`].
    ///
    /// # Errors
    ///
    /// Returns registration, discovery and reporting errors. See [`Self::run_corpus_matrix`].
    pub fn run_corpus_matrix_with<C, Input>(
        &mut self,
        subject_dir: impl AsRef<Path>,
        bind: impl Fn(RecordingKit) -> Input,
    ) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit, Input> + 'static,
        Input: 'static,
    {
        if !self.should_sample::<C, Input>()? {
            return Ok(());
        }
        let manifests = Capture::corpus_manifests(subject_dir.as_ref())?;
        for entry in manifests {
            self.execute_capture::<C, Input>(Some(entry.corpus), &entry.manifest, &bind)?;
        }
        Ok(())
    }

    /// Load one capture manifest and execute all configured samples for it.
    fn execute_capture<C, Input>(
        &mut self,
        corpus: Option<CorpusName>,
        manifest: &Path,
        bind: &impl Fn(RecordingKit) -> Input,
    ) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit, Input>,
    {
        let capture = Capture::load(manifest);
        self.report
            .capture(C::OPERATION, corpus, &capture, self.options.samples)?;
        if let Ok(capture) = capture {
            for sample in 1..=self.options.samples.get() {
                self.sample::<C, Input>(corpus, &capture, SampleNumber(sample), bind)?;
            }
        }
        Ok(())
    }

    /// Restore and measure one fresh sample, then report all available independent judgments.
    fn sample<C, Input>(
        &mut self,
        corpus: Option<CorpusName>,
        capture: &Capture,
        sample: SampleNumber,
        bind: &impl Fn(RecordingKit) -> Input,
    ) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit, Input>,
    {
        let mut report = self.report.sample(C::OPERATION, corpus, sample);
        let operation = <&str>::from(C::OPERATION);
        let Some(outputs) = capture.reference().expected_outputs.get(operation) else {
            report.failed(
                Stage::Prepare,
                ReplayError::new(format!("missing output contract for {operation}")),
                crate::report::reference::unavailable(capture, C::OPERATION),
            )?;
            return Ok(());
        };
        let kit = RecordingKit::for_replay();
        let restored =
            guarded(|| C::prepare(capture, bind(kit.clone()))).and_then(std::convert::identity);
        for audit in kit.take_audits() {
            report.witness(audit.operation, audit.checks)?;
        }
        let Preparation {
            mut prepared,
            expected,
        } = match restored {
            Ok(preparation) => preparation,
            Err(error) => {
                report.failed(
                    Stage::Prepare,
                    error,
                    crate::report::reference::unavailable(capture, C::OPERATION),
                )?;
                return Ok(());
            }
        };
        report.completed(Stage::Prepare)?;
        kit.begin_sample();
        let state = &mut prepared;
        let completed =
            guarded(move || collector::sample(|| ryo_replay_callgrind_region(|| C::run(state))));
        let observed_run = match completed {
            Ok(completed) => completed,
            Err(error) => {
                report.failed(
                    Stage::Run,
                    error,
                    crate::report::reference::unavailable(capture, C::OPERATION),
                )?;
                return Ok(());
            }
        };
        report.completed(Stage::Run)?;
        let elapsed = observed_run.elapsed;
        // Verifiers may inspect the output through additional instrumented production ports.
        // Freeze the measured observations before any of those calls can contribute evidence.
        let observed = kit.observations();
        let mut checks = OracleChecks::default();
        let verified = guarded(|| C::verify(&expected, observed_run.output, &mut checks));
        if let Err(error) = verified {
            checks.verifier_error(error);
        }
        checks.require_outputs(outputs);
        report.oracle(checks)?;
        let observed = match observed {
            Ok(observed) => observed,
            Err(error) => {
                report.failed(
                    Stage::Recording,
                    error,
                    crate::report::reference::unavailable(capture, C::OPERATION),
                )?;
                return Ok(());
            }
        };
        report.points(observed.checks(capture, C::OPERATION))?;
        if !report.verified() {
            return Ok(());
        }
        if matches!(self.options.mode, OutputMode::Audit) {
            let mut audit = OracleChecks::default();
            let result = guarded(|| crate::audit::challenge::<C, Input>(capture, &expected, bind))
                .and_then(std::convert::identity);
            audit.record(String::from("audit.wrong-answer"), result);
            return Ok(report.points(audit)?);
        }
        self.measurements(
            C::OPERATION,
            corpus,
            sample,
            capture,
            observed
                .measured_component(capture, C::OPERATION)
                .unwrap_or(elapsed),
            &observed,
        )
    }

    /// Publish the legacy pricing rows or buffer BMF metrics only after each requirement in this sample passes.
    fn measurements(
        &mut self,
        id: crate::operation::OperationId,
        corpus: Option<CorpusName>,
        sample: SampleNumber,
        capture: &Capture,
        elapsed: collector::Elapsed,
        observed: &Observations,
    ) -> Result<(), ReplayError> {
        if matches!(self.options.mode, OutputMode::Bmf) {
            let wall_ns = u64::try_from(elapsed.wall.as_nanos()).unwrap_or(u64::MAX);
            let cpu_ns = u64::try_from(elapsed.cpu.as_nanos()).unwrap_or(u64::MAX);
            let active_points = u64::try_from(
                observed
                    .points
                    .values()
                    .filter(|totals| totals.counts.calls.0 != 0)
                    .count(),
            )
            .unwrap_or(u64::MAX);
            let answer_count = capture.reference().declared_count(id).map(|count| count.0);
            self.bmf
                .record(id, corpus, wall_ns, cpu_ns, active_points, answer_count);
            return Ok(());
        }
        let operation = <&str>::from(id);
        let sample = sample.0;
        if let Some(count) = capture.reference().declared_count(id) {
            writeln!(
                self.report.writer(),
                "OPERATIONS\t{operation}\tcount={count}"
            )?;
        }
        if let Some(corpus_name) = corpus {
            writeln!(
                self.report.writer(),
                "REPLAY\t{operation}\tsample={sample}\tcorpus={corpus_name}\tcapture={}\twall_ns={}\tthread_cpu_ns={}",
                capture.reference().digest,
                elapsed.wall.as_nanos(),
                elapsed.cpu.as_nanos()
            )?;
        } else {
            writeln!(
                self.report.writer(),
                "REPLAY\t{operation}\tsample={sample}\tcapture={}\twall_ns={}\tthread_cpu_ns={}",
                capture.reference().digest,
                elapsed.wall.as_nanos(),
                elapsed.cpu.as_nanos()
            )?;
        }
        for (point, totals) in observed
            .points
            .iter()
            .filter(|(_, totals)| totals.counts.calls.0 != 0)
        {
            write!(
                self.report.writer(),
                "POINT\t{point}\tcalls={}",
                totals.counts.calls
            )?;
            for (name, value) in &totals.counts.named {
                write!(self.report.writer(), "\t{name}={value}")?;
            }
            writeln!(
                self.report.writer(),
                "\twall_ns={}\tthread_cpu_ns={}",
                totals.wall.as_nanos(),
                totals.cpu.as_nanos()
            )?;
        }
        for (point, observation) in &observed.points {
            for (outcome, count) in &observation.counts.outcomes {
                writeln!(
                    self.report.writer(),
                    "OUTCOME\t{point}\t{outcome}\tcount={count}"
                )?;
            }
        }
        Ok(())
    }

    /// Reject an unmatched selection or unmet requirements across all executed cases.
    ///
    /// # Errors
    ///
    /// Includes the failed check count and first failure; the preceding report contains each verdict.
    pub fn finish(self) -> Result<(), ReplayError> {
        if matches!(self.selection, Selection::Unmatched) {
            return Err(ReplayProblem::NoCases.into());
        }
        match self.options.mode {
            OutputMode::List => Ok(()),
            OutputMode::Sample | OutputMode::Audit => self.report.finish(),
            OutputMode::Bmf => {
                let mut writer = self.report.into_writer_if_passed()?;
                self.bmf.write_json(&mut writer)?;
                Ok(())
            }
        }
    }
}

/// Dedicated non-inlined boundary so Valgrind Callgrind `--toggle-collect` counts strictly the
/// measured production operation and excludes startup, fixture decoding, and oracle verification.
#[inline(never)]
fn ryo_replay_callgrind_region<R>(work: impl FnOnce() -> R) -> R {
    std::hint::black_box(work())
}

/// Convert a case's unwinding panic into a failed stage without swallowing report I/O.
fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, ReplayError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|payload| {
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or_else(|| ReplayProblem::NonTextPanic.description());
        ReplayError::new(format!("panic: {message}"))
    })
}
