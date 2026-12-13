//! Register syntax unions made up of direct branches.
use crate::prepare::concepts::prefix::schema::{ChainState, PrefixCompiler};
use crate::prepare::concepts::prefix::types::PrefixNodeBinding;

/// Bind a deduplicated matcher to a group of compiled syntax branches.
pub(crate) trait UnionRegistration {
    /// Intern a deduplicated
    /// [`MatcherPlan::Union`](crate::prepare::concepts::prefix::types::MatcherPlan::Union)
    /// over already-registerable `Direct` branch chains.
    fn register_union_matcher(
        &self,
        branches: &[ChainState],
        compiler: &mut PrefixCompiler,
        register_chain: impl Fn(&ChainState, &mut PrefixCompiler) -> Option<PrefixNodeBinding>,
    ) -> Option<PrefixNodeBinding>;
}
