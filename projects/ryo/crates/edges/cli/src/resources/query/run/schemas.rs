//! The shape of the data this command does not control: its arguments become the service's request,
//! and the service's end becomes what the command reports.

use crate::outcome::remedy::{Next, PASS_TEXT_REMEDY, Remedy, RemedyText};
use crate::output::render::types::Document;
use crate::output::schemas::RowsSchemaError;
use ryo_query::{MemoryBudget, MemoryBytes, RowLimit, RowsError, RunReport, RunRequest};
use ryo_ryoql::{QueryView, RyoQlQuery};

/// Why the arguments were refused, or the queries could not be answered.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RunSchemaError {
    /// A query text is empty.
    #[error("the query text is empty")]
    BlankText,
    /// The queries could not be answered: what is wrong, as `ryo_query` says it.
    #[error("{0}")]
    Failed(RowsError),
    /// Whoever reads the answer stopped reading, so it was not finished.
    #[error("whoever reads the answer stopped reading")]
    OutputClosed,
    /// The answer could not be written.
    #[error("output: {0}")]
    Output(String),
}

/// Owned command-line input schema converting into a validated [`RunRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunSchema {
    /// Repository root path text.
    pub(super) root: String,
    /// Raw RyoQL `--text` arguments.
    pub(super) texts: Vec<String>,
    /// Row display limit requested on the command line.
    pub(super) limit: u64,
}

impl TryFrom<RunSchema> for RunRequest {
    type Error = RunSchemaError;

    fn try_from(schema: RunSchema) -> Result<Self, Self::Error> {
        let mut queries = Vec::with_capacity(schema.texts.len());
        for each in &schema.texts {
            let query = RyoQlQuery::try_from(QueryView::from(each.as_str()))
                .map_err(|_refused| RunSchemaError::BlankText)?;
            queries.push(query);
        }
        let capped = usize::try_from(schema.limit).unwrap_or(usize::MAX);
        Ok(Self {
            root: schema.root.into(),
            queries,
            limit: RowLimit::from(capped),
        })
    }
}

/// Default row limit sourced from `ryo_query::RowLimit::default()`.
#[must_use = "use as the default clap --limit argument value"]
pub(super) fn default_limit() -> u64 {
    u64::try_from(usize::from(RowLimit::default())).unwrap_or(u64::MAX)
}

/// Checks each `--text` argument and builds a [`RunRequest`] with saturated [`RowLimit`].
///
/// # Errors
///
/// Returns [`RunSchemaError::BlankText`] if any query text is empty or whitespace-only.
pub(super) fn request(
    root: String,
    texts: &[String],
    limit: u64,
) -> Result<RunRequest, RunSchemaError> {
    RunRequest::try_from(RunSchema {
        root,
        texts: texts.to_vec(),
        limit,
    })
}

/// Converts `--memory-budget` bytes into a [`MemoryBudget`]: zero means machine memory.
#[must_use = "pass MemoryBudget into query run composition"]
pub(super) fn memory(bytes: u64) -> MemoryBudget {
    std::num::NonZeroU64::new(bytes).map_or(MemoryBudget::Machine, |limit| {
        MemoryBudget::Bytes(MemoryBytes::from(limit.get()))
    })
}

/// Maps an output stream I/O failure to [`RunSchemaError`].
#[must_use = "propagate stream write failure as RunSchemaError"]
pub(super) fn unwritten(error: &std::io::Error) -> RunSchemaError {
    if error.kind() == std::io::ErrorKind::BrokenPipe {
        RunSchemaError::OutputClosed
    } else {
        RunSchemaError::Output(error.to_string())
    }
}

/// Treats a closed downstream pipe (`BrokenPipe`) as a clean end; propagates any other failure.
///
/// # Errors
///
/// Returns any error other than [`RunSchemaError::OutputClosed`].
pub(super) fn delivered(ended: Result<(), RunSchemaError>) -> Result<(), RunSchemaError> {
    match ended {
        Err(RunSchemaError::OutputClosed) => Ok(()),
        other => other,
    }
}

/// Writes `report` to `out` in `document` framing, translating stream errors to [`RunSchemaError`].
///
/// # Errors
///
/// Returns [`RunSchemaError::OutputClosed`] on `BrokenPipe` or [`RunSchemaError::Output`] on any
/// other stream error.
pub(super) fn write_report<W>(
    report: &RunReport,
    out: W,
    document: Document,
) -> Result<(), RunSchemaError>
where
    W: std::io::Write,
{
    crate::output::write_rows(out, document, report).map_err(|error| match error {
        RowsSchemaError::Closed => RunSchemaError::OutputClosed,
        RowsSchemaError::Failed { reason } => RunSchemaError::Output(reason),
    })
}

/// What the user does next about a refusal of the arguments or run.
impl Remedy for RunSchemaError {
    fn next(&self) -> Next {
        match self {
            Self::BlankText => Next::Fix(RemedyText::from(PASS_TEXT_REMEDY)),
            Self::Failed(error) => Remedy::next(error),
            Self::OutputClosed | Self::Output(_) => Next::Fix(RemedyText::from(
                "give the command a stdout that takes its answer, or pass `--quiet`",
            )),
        }
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
