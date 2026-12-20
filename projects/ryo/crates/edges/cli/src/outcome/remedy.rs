//! What the user does next about each error a command can end with (clig.dev, Errors),
//! printed as `help:` under it by `crate::output::fail`. Each product implements
//! [`RemedyServicePort`] here for every error type its commands fail with, and every match names
//! every variant: a wildcard is refused, so a new variant does not compile until it is
//! given its next step.
#![deny(clippy::wildcard_enum_match_arm)]
use ryo_language::author::errors::FixedNamesError;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::types::FailedPort;
use ryo_ryoql::check::types::RefusedKind;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use std::fmt::{Display, Formatter, Result as FmtResult};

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

impl Display for Next {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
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
pub(crate) trait RemedyServicePort {
    /// What the user does next.
    fn next(&self) -> Next;
}

/// Service wrapping a resolved [`Next`] remedy behind [`RemedyServicePort`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemedyService {
    /// Resolved next step presented under an error message.
    pub(crate) next: Next,
}

impl RemedyServicePort for RemedyService {
    fn next(&self) -> Next {
        self.next.clone()
    }
}

/// A linked language declared invalid fixed names: a bug in the linked language provider.
impl From<&FixedNamesError> for Next {
    fn from(error: &FixedNamesError) -> Self {
        match error {
            FixedNamesError::CapacityExceeded
            | FixedNamesError::Empty { .. }
            | FixedNamesError::Twice { .. } => Self::Report,
        }
    }
}

/// A query the validator refused: wrong text is fixed in the text, a word for a kind in the word.
impl From<&ValidateError> for Next {
    fn from(error: &ValidateError) -> Self {
        match error {
            ValidateError::Refused { error } => match error.kind {
                RefusedKind::Syntax => Self::Fix(RemedyText::from(
                    "correct the query text at the byte the message names",
                )),
                RefusedKind::UnknownRelation => Self::Fix(RemedyText::from(
                    "correct the relation name in the query text",
                )),
                RefusedKind::Type | RefusedKind::Invalid => Self::Fix(RemedyText::from(
                    "correct the query text where the message says",
                )),
            },
            ValidateError::Uncompilable { .. } => Self::Fix(RemedyText::from(
                "correct the query text where the message says",
            )),
            ValidateError::UnknownKind { .. } => Self::Fix(RemedyText::from(
                "correct the kind the query text compares with",
            )),
        }
    }
}

/// Every `QueryError` variant named explicitly without wildcards.
impl From<&QueryError> for Next {
    fn from(error: &QueryError) -> Self {
        match error {
            QueryError::Query { .. }
            | QueryError::Rule { .. }
            | QueryError::MissingParameter { .. }
            | QueryError::Unrunnable { .. } => Self::Fix(RemedyText::from(
                "correct the query text; `ryo query validate --text <query>` checks it without running it",
            )),
            QueryError::ObservationBindings { .. } => Self::Fix(RemedyText::from(
                "correct the declared observation producer and output bindings",
            )),
            QueryError::PathNotText { .. }
            | QueryError::Io {
                what: FailedPort::Corpus,
                ..
            } => Self::Fix(RemedyText::from(
                "give `--root` a directory that exists and can be read",
            )),
            QueryError::MemoryBudgetExceeded { .. }
            | QueryError::Io {
                what: FailedPort::Memory,
                ..
            } => Self::Fix(RemedyText::from(
                "raise `--memory-budget`, or run on a smaller repository",
            )),
            QueryError::Io {
                what: FailedPort::Cache,
                ..
            }
            | QueryError::DuplicateHostRelation { .. }
            | QueryError::Execution { .. }
            | QueryError::HostCellKind { .. }
            | QueryError::HostRowWidth { .. }
            | QueryError::Language { .. }
            | QueryError::SourceLanguage { .. } => Self::Report,
        }
    }
}
