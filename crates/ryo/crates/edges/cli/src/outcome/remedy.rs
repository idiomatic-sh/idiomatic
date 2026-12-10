//! What the user does next about each error a command can end with (clig.dev, Errors),
//! printed as `help:` under it by `crate::output::fail`. Each product implements
//! [`Remedy`] here for every error type its commands fail with, and every match names
//! every variant: a wildcard is refused, so a new variant does not compile until it is
//! given its next step.
#![deny(clippy::wildcard_enum_match_arm)]

#[cfg(test)]
#[path = "remedy_test.rs"]
mod tests;

/// Shared remedy instruction when `--text` is blank on a query command.
pub(crate) const PASS_TEXT_REMEDY: &str = "pass the query with `--text`";

/// Instruction text saying what the user should change in their input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemedyText(pub(crate) String);

impl RemedyText {
    /// Borrows the instruction text.
    #[must_use = "inspect or format the remedy text"]
    pub(crate) fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl From<&str> for RemedyText {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl From<String> for RemedyText {
    fn from(text: String) -> Self {
        Self(text)
    }
}

/// What the user does next about an error, printed as `help:` under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    /// What to change, said as an instruction.
    Fix(RemedyText),
    /// Nothing the user did: a bug, to report at the repository's issues.
    Report,
}

impl std::fmt::Display for Next {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fix(change) => f.write_str(change.as_str()),
            Self::Report => write!(
                f,
                "this is a bug in {} {}; please report it, with the command line you ran: {}/issues/new",
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
                env!("CARGO_PKG_REPOSITORY"),
            ),
        }
    }
}

/// An error that says what to do about it.
pub(crate) trait Remedy {
    /// What the user does next.
    fn next(&self) -> Next;
}

/// The progress line's subscriber could not be installed: another was installed first, which no
/// command line the user writes can cause.
impl Remedy for tracing::subscriber::SetGlobalDefaultError {
    fn next(&self) -> Next {
        Next::Report
    }
}

/// A linked language declared invalid fixed names: a bug in the linked language provider.
impl Remedy for ryo_language::FixedNamesError {
    fn next(&self) -> Next {
        Next::Report
    }
}

/// A query the validator refused: wrong text is fixed in the text, a word for a kind in the word.
impl Remedy for ryo_validate::ValidateError {
    fn next(&self) -> Next {
        use ryo_ryoql::RefusedKind;
        use ryo_validate::ValidateError;
        match self {
            ValidateError::Refused { error } => match error.kind {
                RefusedKind::Syntax => Next::Fix(RemedyText::from(
                    "correct the query text at the byte the message names",
                )),
                RefusedKind::UnknownRelation => Next::Fix(RemedyText::from(
                    "correct the relation name in the query text",
                )),
                RefusedKind::Type | RefusedKind::Invalid => Next::Fix(RemedyText::from(
                    "correct the query text where the message says",
                )),
            },
            ValidateError::Uncompilable { .. } => Next::Fix(RemedyText::from(
                "correct the query text where the message says",
            )),
            ValidateError::UnknownKind { .. } => Next::Fix(RemedyText::from(
                "correct the kind the query text compares with",
            )),
        }
    }
}

/// Every `QueryError` variant named explicitly (no wildcard arm).
impl Remedy for ryo_query::QueryError {
    fn next(&self) -> Next {
        use ryo_query::{Port, QueryError};
        match self {
            QueryError::Rule { .. }
            | QueryError::MissingParameter { .. }
            | QueryError::Unrunnable { .. } => Next::Fix(RemedyText::from(
                "correct the query text; `ryo query validate --text <query>` checks it without running it",
            )),
            QueryError::ObservationBindings { .. } => Next::Fix(RemedyText::from(
                "correct the declared observation producer and output bindings",
            )),
            QueryError::PathNotText { .. }
            | QueryError::Io {
                what: Port::Corpus, ..
            } => Next::Fix(RemedyText::from(
                "give `--root` a directory that exists and can be read",
            )),
            QueryError::TooLarge { .. }
            | QueryError::MemoryBudgetExceeded { .. }
            | QueryError::Io {
                what: Port::Memory, ..
            } => Next::Fix(RemedyText::from(
                "raise `--memory-budget`, or run on a smaller repository",
            )),
            QueryError::DuplicateHostRelation { .. }
            | QueryError::Execution { .. }
            | QueryError::HostCellKind { .. }
            | QueryError::HostRowWidth { .. }
            | QueryError::Io {
                what: Port::Language | Port::Scheduler | Port::Store,
                ..
            }
            | QueryError::ObservationExecution { .. }
            | QueryError::ProjectPath { .. }
            | QueryError::Provider { .. }
            | QueryError::SourceLanguage { .. } => Next::Report,
        }
    }
}

/// Every `RowsError` variant mapped to its user next step (`#[non_exhaustive]`).
impl Remedy for ryo_query::RowsError {
    fn next(&self) -> Next {
        use ryo_query::{Port, RowsError};
        match self {
            RowsError::Query { .. } => Next::Fix(RemedyText::from(
                "correct the query text; `ryo query validate --text <query>` checks it without running it",
            )),
            RowsError::PathNotText { .. }
            | RowsError::Io {
                what: Port::Corpus, ..
            } => Next::Fix(RemedyText::from(
                "give `--root` a directory that exists and can be read",
            )),
            RowsError::TooLarge { .. }
            | RowsError::MemoryBudgetExceeded { .. }
            | RowsError::Io {
                what: Port::Memory, ..
            } => Next::Fix(RemedyText::from(
                "raise `--memory-budget`, or run on a smaller repository",
            )),
            RowsError::Evaluate { .. } => Next::Fix(RemedyText::from(
                "correct the arguments of the operation the message names",
            )),
            RowsError::Language { .. }
            | RowsError::Io {
                what: Port::Language | Port::Scheduler | Port::Store,
                ..
            }
            | _ => Next::Report,
        }
    }
}
