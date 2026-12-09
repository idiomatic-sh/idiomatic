//! Failures returned by the `validate` use case.

use super::types::LocatedSuffix;
use ryo_ryoql::{Attribution, QuerySpan, RefusalMessage, RefusedQuery};

/// Why a query is not valid; each refusal has its own variant.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValidateError {
    /// The text or its types are wrong: a check refusal, or the plan's typed checks (`PlanError::Refused`).
    #[error("{error}{}", LocatedSuffix(&error.origin))]
    Refused {
        /// The refusal with its kind, message, span and origin.
        error: RefusedQuery,
    },
    /// A plan-only error over the whole root, or an admission fault preserving the failing step span and source.
    #[error("{error}{}", LocatedSuffix(&error.origin))]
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
