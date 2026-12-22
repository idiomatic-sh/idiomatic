//! Reachability on one borrowed graph.
use crate::pack_compile::schema::Capture;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::FileFlow;
use ryo_language::{ByteSpan, Count};
use ryo_ryoql::pattern::types::PathQuery;
/// Evaluate a validated path predicate in a captured region.
pub trait FlowReachabilityServicePort {
    /// Return the owner range or the selected witness ranges.
    /// # Errors
    /// A dangling graph coordinate is a provider failure.
    fn paths(
        &self,
        graph: &FileFlow,
        entry: Count,
        query: &PathQuery,
        owner: Capture,
    ) -> Result<Vec<ByteSpan>, WalkError>;
}
