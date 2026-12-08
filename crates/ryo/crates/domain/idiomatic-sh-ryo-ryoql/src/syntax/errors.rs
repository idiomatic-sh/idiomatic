//! The `syntax` port's failures.

use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::RefusalMessage;

/// Why the `syntax` port failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SyntaxError {
    /// The text is not RyoQL.
    #[error("{message} at byte {}", usize::from(span.start))]
    Unreadable {
        /// Where the text stops making sense.
        span: QuerySpan,
        /// What was expected there.
        message: RefusalMessage,
    },
    /// A fragment source failed while parsing or linking, with its original bytes and trace.
    #[error("{message} in query source `{source_id}` at byte {offset}", source_id = origin.source_id, offset = usize::from(origin.span.start))]
    Located {
        /// The original source and import/call path.
        origin: QueryOrigin,
        /// What failed.
        message: RefusalMessage,
    },
}

/// Why a query source bundle was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QueryBundleError {
    /// A named root contains no text.
    #[error("root query text is blank")]
    BlankRootText,
    /// Standalone query contains no text.
    #[error("a query is not blank")]
    BlankQuery,
    /// Source name contains only whitespace.
    #[error("query source id is blank")]
    BlankSourceId,
    /// Two documents have the same logical name.
    #[error("query source id `{id}` is duplicated")]
    DuplicateSourceId {
        /// Repeated name.
        id: QuerySourceId,
    },
}
