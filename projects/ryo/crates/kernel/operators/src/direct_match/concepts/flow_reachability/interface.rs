//! Reachability on one borrowed graph.
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::FileFlow;
use ryo_language::{ByteSpan, Count};
use ryo_plan::pattern_plan::types::BoundPathQuery;
/// Ordered list of control-flow witness or owner spans returned by [`FlowReachabilityServicePort::paths`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowPathSpanList(pub Vec<ByteSpan>);

/// Evaluate a validated path predicate in a captured region.
pub trait FlowReachabilityServicePort: Send + Sync {
    /// Return the owner range or the selected witness ranges.
    /// # Errors
    /// A dangling graph coordinate is a provider failure.
    fn paths(
        &self,
        graph: &FileFlow,
        entry: Count,
        query: &BoundPathQuery,
        owner: ByteSpan,
    ) -> Result<FlowPathSpanList, WalkError>;
}
