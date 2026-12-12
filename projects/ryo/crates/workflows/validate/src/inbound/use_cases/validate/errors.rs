//! Failures returned by the `validate` use case.

use super::service::{attributed_origin, write_located_suffix, write_refused_query};
use super::types::{LocatedSuffix, RefusedDisplay};
use core::fmt;
use ryo_ryoql::{Attribution, QuerySpan, RefusalMessage, RefusedQuery};

/// Why a query is not valid; each refusal has its own variant.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValidateError {
    /// The text or its types are wrong: a check refusal, or the plan's typed checks (`PlanError::Refused`).
    #[error("{}", RefusedDisplay(error))]
    Refused {
        /// The refusal with its kind, message, span and origin.
        error: RefusedQuery,
    },
    /// A plan-only error over the whole root, or an admission fault preserving the failing step span and source.
    #[error("{}", RefusedDisplay(error))]
    Uncompilable {
        /// The refusal, made by RyoQL's `From<CheckError>` with its effective span.
        error: RefusedQuery,
    },
    /// The query compares a kind no linked language has.
    #[error("{reason}{}", LocatedSuffix(origin))]
    UnknownKind {
        /// The plan's message for the unknown kind: `PlanError::UnknownKind`'s Display.
        reason: RefusalMessage,
        /// Where the word is compared: `Located` or `Unlocated`.
        origin: Attribution,
        /// Named or traced comparison span, otherwise the whole root in bytes.
        span: QuerySpan,
    },
}

impl fmt::Display for RefusedDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_refused_query(self.0, f)
    }
}

impl fmt::Display for LocatedSuffix<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match attributed_origin(self.0) {
            Some(origin) => write_located_suffix(origin, f),
            None => Ok(()),
        }
    }
}
