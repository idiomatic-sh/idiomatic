//! What the `refusal` port asks when attributing a source span to a refused query.

use super::types::Refusal;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// Explains why a lowered rule query was refused, with a source span when available.
pub(crate) trait RefusalOutboundPort: Send + Sync {
    /// Evaluates `query` against `hosted` declarations and returns a spanned or unspanned refusal.
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal;
}
