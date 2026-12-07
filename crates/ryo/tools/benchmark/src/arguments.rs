//! Translate package bench arguments to typed replay options.
use crate::{artifacts::RecordedOperation, error::ReplayError};
use std::{ffi::OsString, num::NonZeroUsize};

#[derive(Debug)]
/// Whether to list cases or measure their execution.
pub(crate) enum OutputMode {
    /// Print selected case names.
    List,
    /// Execute and verify selected cases.
    Sample,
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
    /// List or execute the selected operations.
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

/// Decode the arguments passed to the Cargo bench binary.
pub(crate) fn parse(args: impl IntoIterator<Item = String>) -> Result<ReplayOptions, ReplayError> {
    let mut args = args.into_iter().filter(|argument| argument != "--bench");
    let mut options = ReplayOptions {
        selected: CaseSelection::All,
        samples: NonZeroUsize::MIN.saturating_add(2),
        mode: OutputMode::Sample,
    };
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--list" => options.mode = OutputMode::List,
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
    Ok(options)
}
