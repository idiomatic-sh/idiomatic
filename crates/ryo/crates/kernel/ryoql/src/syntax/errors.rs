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

/// Located failure raised while desugaring `syntax_path(...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxPathError {
    /// Span of the offending `syntax_path(...)` call.
    pub span: QuerySpan,
    /// Exact validation reason.
    pub fault: SyntaxPathFault,
}

/// Why a `syntax_path(...)` call was refused during desugaring.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SyntaxPathFault {
    /// Required `from` argument was omitted.
    #[error("`syntax_path` requires a `from` argument")]
    MissingFrom,
    /// Required `kinds` argument was omitted.
    #[error("`syntax_path` requires a `kinds` argument")]
    MissingKinds,
    /// `from` was supplied more than once.
    #[error("duplicate argument `from` in `syntax_path`")]
    DuplicateFrom,
    /// `id` was supplied more than once.
    #[error("duplicate argument `id` in `syntax_path`")]
    DuplicateId,
    /// `kinds` was supplied more than once.
    #[error("duplicate argument `kinds` in `syntax_path`")]
    DuplicateKinds,
    /// `from` was neither a step nor a non-empty relation string.
    #[error("`syntax_path` `from` argument must name a step or relation")]
    InvalidFrom,
    /// `id` was neither a column name string nor word.
    #[error("`syntax_path` `id` argument must name a column")]
    InvalidId,
    /// `id` was blank.
    #[error("`syntax_path` `id` argument must not be empty")]
    BlankId,
    /// `kinds` was not a list literal.
    #[error("`syntax_path` `kinds` argument must be a list of node kind strings")]
    KindsNotList,
    /// `kinds` was an empty list.
    #[error("`syntax_path` `kinds` list must not be empty")]
    EmptyKinds,
    /// An element of `kinds` was not a string literal.
    #[error("`syntax_path` `kinds` elements must be string literals")]
    KindNotString,
    /// An element of `kinds` was blank.
    #[error("`syntax_path` `kinds` elements must not be empty")]
    BlankKind,
    /// An unrecognized argument name was supplied.
    #[error("unknown argument `{}` in `syntax_path`", crate::program::service::spelling(.name))]
    UnknownArgument {
        /// The unexpected argument name.
        name: crate::query_tokens::types::ArgumentName,
    },
}
