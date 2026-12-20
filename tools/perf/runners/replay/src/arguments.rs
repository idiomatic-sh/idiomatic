//! Translate package bench arguments to typed replay options.
use crate::{artifacts::RecordedOperation, error::ReplayError};
use std::{
    ffi::{OsStr, OsString},
    num::NonZeroUsize,
};

#[derive(Clone, Copy, Debug)]
/// Whether to list cases, report text output, or emit Asymptote BMF JSON.
pub(crate) enum OutputMode {
    /// Print selected case names.
    List,
    /// Execute and verify selected cases in the default human-readable format.
    Sample,
    /// Challenge the verifier with altered reference data after a clean run.
    Audit,
    /// Execute and verify selected cases and emit Asymptote BMF JSON.
    Bmf,
}

/// Operations requested by the user.
#[derive(Debug)]
pub(crate) enum CaseSelection {
    /// Select all registered cases.
    All,
    /// Select only the operation with this name.
    Named(RecordedOperation),
}

/// Selection, output mode and independent sample count for one bench invocation.
#[derive(Debug)]
pub(crate) struct ReplayOptions {
    /// Exact operation name, or every registered operation when absent.
    pub selected: CaseSelection,
    /// Number of preparations per operation.
    pub samples: NonZeroUsize,
    /// List, execute in text mode, or execute in BMF JSON mode.
    pub mode: OutputMode,
}

/// Convert native OS arguments at the command boundary.
pub(crate) fn parse_os(
    args: impl IntoIterator<Item = impl Into<OsString>>,
) -> Result<ReplayOptions, ReplayError> {
    let text = args
        .into_iter()
        .map(|argument| {
            argument.into().into_string().map_err(|argument| {
                ReplayError::new(format!(
                    "replay arguments must be valid UTF-8: {}",
                    argument.display()
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    parse(text)
}

/// Apply an optional `RYO_REPLAY_FORMAT` environment override without displacing `--list`.
pub(crate) fn apply_env_format(
    options: &mut ReplayOptions,
    format: Option<&OsStr>,
) -> Result<(), ReplayError> {
    let Some(raw) = format else {
        return Ok(());
    };
    let text = raw.to_str().ok_or_else(|| {
        ReplayError::new(format!(
            "RYO_REPLAY_FORMAT must be valid UTF-8: {}",
            raw.to_string_lossy()
        ))
    })?;
    match text.trim() {
        "" | "text" => Ok(()),
        "bmf" => {
            if matches!(options.mode, OutputMode::Sample) {
                options.mode = OutputMode::Bmf;
            }
            Ok(())
        }
        other => Err(ReplayError::new(format!(
            "unknown RYO_REPLAY_FORMAT {other}; expected text or bmf"
        ))),
    }
}

/// Remove harness mode flags so explicit test mode runs the same workloads as Cargo without flags.
pub fn bench_args<T>(args: impl IntoIterator<Item = T>) -> impl Iterator<Item = T>
where
    T: AsRef<OsStr>,
{
    args.into_iter().filter(|arg| {
        let flag = arg.as_ref();
        flag != "--bench" && flag != "--test"
    })
}

/// Decode the arguments passed to the Cargo bench binary.
pub(crate) fn parse(args: impl IntoIterator<Item = String>) -> Result<ReplayOptions, ReplayError> {
    let mut args = bench_args(args);
    let mut options = ReplayOptions {
        selected: CaseSelection::All,
        samples: NonZeroUsize::MIN.saturating_add(2),
        mode: OutputMode::Sample,
    };
    let mut audit = false;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--audit" => audit = true,
            "--list" => options.mode = OutputMode::List,
            "--bmf" => {
                if !matches!(options.mode, OutputMode::List) {
                    options.mode = OutputMode::Bmf;
                }
            }
            "--case" => {
                options.selected = CaseSelection::Named(RecordedOperation(
                    args.next()
                        .ok_or_else(|| ReplayError::new("--case requires a name"))?,
                ));
            }
            "--samples" => {
                let value = args
                    .next()
                    .ok_or_else(|| ReplayError::new("--samples requires a count"))?;
                options.samples = value
                    .parse::<NonZeroUsize>()
                    .map_err(|error| ReplayError::new(format!("invalid sample count: {error}")))?;
            }
            _ => return Err(ReplayError::new(format!("unknown replay option {flag}"))),
        }
    }
    if audit {
        if !matches!(options.mode, OutputMode::Sample) {
            return Err(ReplayError::new(
                "--audit cannot be combined with --bmf or --list",
            ));
        }
        options.mode = OutputMode::Audit;
        options.samples = NonZeroUsize::MIN;
    }
    Ok(options)
}

/// Whether a harness-free conformance target was invoked with replay selection or sampling.
#[must_use]
pub fn selected_from_args(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> bool {
    args.into_iter().any(|argument| {
        matches!(
            argument.as_ref().to_str(),
            Some("--audit" | "--case" | "--samples" | "--list" | "--bmf")
        )
    })
}

/// Answer libtest discovery for a harness-free conformance binary.
/// Plain `--list` belongs to the replay CLI. Discovery must never run the suite.
///
/// # Errors
/// Returns a write failure if the test name cannot reach the runner.
pub fn list_conformance(
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    mut output: impl std::io::Write,
) -> std::io::Result<bool> {
    let args: Vec<_> = args.into_iter().collect();
    let mut flags = args.iter().map(AsRef::as_ref);
    if flags.next() != Some(OsStr::new("--list"))
        || flags.next() != Some(OsStr::new("--format"))
        || flags.next() != Some(OsStr::new("terse"))
    {
        return Ok(false);
    }
    match (flags.next(), flags.next()) {
        (None, _) => writeln!(output, "conformance: test")?,
        (Some(flag), None) if flag == "--ignored" => {}
        _ => return Ok(false),
    }
    Ok(true)
}
