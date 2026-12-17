//! Public front-check failures, attributed to the document that wrote them.
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::RefusalMessage;
use ryo_relations::description::types::RelationName;
/// Reason a syntax tree or its declarations could not be checked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CheckError {
    /// Invalid declaration, reference or call.
    #[error("{message}")]
    Invalid {
        /// Source span.
        span: QuerySpan,
        /// Source diagnostic.
        message: RefusalMessage,
    },
    /// Refusal attributed to an imported source or root step.
    #[error("{error} (from `{source}` at byte {offset})",source=origin.source_id,offset=usize::from(origin.span.start))]
    Located {
        /// Source attribution.
        origin: QueryOrigin,
        /// Underlying refusal.
        error: Box<CheckError>,
    },
    /// Invalid observation input declarations.
    #[error("invalid observation inputs: {message}")]
    ObservationInputs {
        /// Actual refusal.
        message: RefusalMessage,
    },
    /// Root or fragment syntax was unreadable.
    #[error("{message} at byte {}",usize::from(span.start))]
    Syntax {
        /// Source span.
        span: QuerySpan,
        /// Parser diagnostic.
        message: RefusalMessage,
    },
    /// Invalid type in the query.
    #[error("{message}")]
    Type {
        /// Source span.
        span: QuerySpan,
        /// Type diagnostic.
        message: RefusalMessage,
    },
    /// The query reads an unknown relation.
    #[error("no relation named `{}`",name.as_ref())]
    UnknownRelation {
        /// Written relation.
        name: RelationName,
        /// Source range.
        span: QuerySpan,
    },
}
