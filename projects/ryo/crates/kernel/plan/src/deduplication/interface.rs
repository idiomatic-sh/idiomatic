//! Resolve repeated names before lowering relation or constant arguments.
use super::types::DeduplicatedArgs;
use ryo_ryoql::query_syntax::types::Argument;
/// Resolve repeated names before lowering relation or constant arguments.
pub trait DeduplicationServicePort: Send + Sync {
    /// Deduplicate call arguments keeping each name at its first position with its last value.
    fn deduplicate_args<'a>(&self, arguments: &'a [Argument]) -> DeduplicatedArgs<'a>;
}
