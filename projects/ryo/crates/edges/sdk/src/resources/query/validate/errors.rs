//! Failures returned by SDK query validation.

use core::fmt::{Display, Formatter, Result as FmtResult};
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{Attribution, QueryOrigin, QuerySpan, RefusalMessage};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError as CoreValidateError;

/// Standalone source identifier omitted from attributed origin suffixes.
const ANONYMOUS_SOURCE: &[u8] = b"<query>";

/// Why a query is not valid; each refusal has its own variant.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValidateError {
    /// The text or its types are wrong: a check refusal, or the plan's typed checks.
    #[error("{}", RefusedDisplay(error))]
    Refused {
        /// The refusal with its kind, message, span and origin.
        error: RefusedQuery,
    },
    /// A plan-only error over the whole root, or an admission fault preserving the failing step span and source.
    #[error("{}", RefusedDisplay(error))]
    Uncompilable {
        /// The refusal with its effective span.
        error: RefusedQuery,
    },
    /// The query compares a kind no linked language has.
    #[error("{reason}{}", AttributedOrigin::from(origin))]
    UnknownKind {
        /// The plan's message for the unknown kind.
        reason: RefusalMessage,
        /// Where the word is compared: `Located` or `Unlocated`.
        origin: Attribution,
        /// Named or traced comparison span, otherwise the whole root in bytes.
        span: QuerySpan,
    },
}

/// Formatting wrapper writing a [`RefusedQuery`] and its attributed source suffix.
#[derive(Clone, Copy, Debug)]
struct RefusedDisplay<'a>(&'a RefusedQuery);

/// Named or traced query location shared by error spans and their display.
#[derive(Clone, Copy, Debug)]
struct AttributedOrigin<'a>(Option<&'a QueryOrigin>);

impl Display for RefusedDisplay<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let error = self.0;
        let origin = AttributedOrigin::from(&error.origin);
        if origin.0.is_some() && error.kind == RefusedKind::Syntax {
            Display::fmt(&error.message, f)?;
        } else {
            Display::fmt(error, f)?;
        }
        Display::fmt(&origin, f)
    }
}

impl Display for AttributedOrigin<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self.0 {
            Some(origin) => write!(
                f,
                " in query source `{}` at byte {}",
                origin.source_id.as_ref(),
                usize::from(origin.span.start),
            ),
            None => Ok(()),
        }
    }
}

impl<'a> From<&'a Attribution> for AttributedOrigin<'a> {
    fn from(attribution: &'a Attribution) -> Self {
        Self(match attribution {
            Attribution::Located(origin)
                if origin.source_id.as_ref().as_bytes() != ANONYMOUS_SOURCE
                    || !origin.trace.as_ref().is_empty() =>
            {
                Some(origin)
            }
            Attribution::Located(_) | Attribution::Unlocated => None,
        })
    }
}

impl From<CoreValidateError> for ValidateError {
    fn from(error: CoreValidateError) -> Self {
        match error {
            CoreValidateError::Refused { error } => Self::Refused { error },
            CoreValidateError::Uncompilable { error } => Self::Uncompilable { error },
            CoreValidateError::UnknownKind {
                reason,
                origin,
                span,
            } => Self::UnknownKind {
                reason,
                origin,
                span,
            },
        }
    }
}

impl From<ValidateError> for CoreValidateError {
    fn from(error: ValidateError) -> Self {
        match error {
            ValidateError::Refused { error } => Self::Refused { error },
            ValidateError::Uncompilable { error } => Self::Uncompilable { error },
            ValidateError::UnknownKind {
                reason,
                origin,
                span,
            } => Self::UnknownKind {
                reason,
                origin,
                span,
            },
        }
    }
}
