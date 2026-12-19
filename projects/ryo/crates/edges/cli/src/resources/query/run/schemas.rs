//! The shape of the data this command does not control: its arguments become the service's request,
//! and the service's end becomes what the command reports.
use super::interface::{RunArguments, RunInput, RunOptions};
use crate::outcome::remedy::{Next, PASS_TEXT_REMEDY, RemedyText};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::types::{
    MaxRows, MemorySelection, QueryMemoryBytes, RunRequest,
};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::io::{Error as IoError, ErrorKind};
use std::num::NonZeroU64;

/// Why the arguments were refused, or the queries could not be answered.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RunSchemaError {
    /// A query text is empty.
    #[error("the query text is empty")]
    BlankText,
    /// The queries could not be answered: what is wrong, as `ryo_query` says it.
    #[error("{0}")]
    Failed(QueryError),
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
            limit: MaxRows::from(capped),
        })
    }
}

/// Default row limit sourced from `MaxRows::default()`.
#[must_use = "use as the default clap --limit argument value"]
pub(super) fn default_limit() -> u64 {
    u64::try_from(usize::from(MaxRows::default())).unwrap_or(u64::MAX)
}

impl RunArguments {
    /// Separate the caller's memory settings without starting any workers.
    pub(crate) fn select(self) -> RunOptions {
        RunOptions {
            input: RunInput {
                text: self.text,
                limit: self.limit,
            },
            memory: memory(self.memory_budget),
        }
    }
}

impl RunInput {
    /// Check the parsed query texts before opening any worker.
    ///
    /// # Errors
    ///
    /// Returns [`RunSchemaError::BlankText`] on an empty or whitespace-only query.
    pub(super) fn checked(self, root: String) -> Result<RunRequest, RunSchemaError> {
        RunRequest::try_from(RunSchema {
            root,
            texts: self.text,
            limit: self.limit,
        })
    }
}

/// Converts `--memory-budget` bytes into a [`MemorySelection`]: zero means machine memory.
#[must_use = "pass MemorySelection into query run composition"]
pub(super) fn memory(bytes: u64) -> MemorySelection {
    NonZeroU64::new(bytes).map_or(MemorySelection::SysinfoMachine, |limit| {
        MemorySelection::SysinfoBytes(QueryMemoryBytes::from(limit.get()))
    })
}

/// Maps an output stream I/O failure to [`RunSchemaError`].
#[must_use = "propagate stream write failure as RunSchemaError"]
pub(super) fn unwritten(error: &IoError) -> RunSchemaError {
    if error.kind() == ErrorKind::BrokenPipe {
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

impl RunSchemaError {
    /// What the user does next about a refusal of the arguments or run.
    #[must_use = "report the remedy alongside the error"]
    pub(crate) fn next_action(&self) -> Next {
        match self {
            Self::BlankText => Next::Fix(RemedyText::from(PASS_TEXT_REMEDY)),
            Self::Failed(inner) => Next::from(inner),
            Self::OutputClosed | Self::Output(_) => Next::Fix(RemedyText::from(
                "give the command a stdout that takes its answer, or pass `--quiet`",
            )),
        }
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
