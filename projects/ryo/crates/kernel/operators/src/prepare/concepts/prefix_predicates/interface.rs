//! Mandatory syntax kinds and residual predicates for direct matchers.
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::CompiledExpr;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::PrefixCondition;

/// Resolve a direct predicate against the finite set of eligible syntax kinds.
pub trait PrefixPredicatesServicePort {
    /// Retain only the checks not already proved by kind dispatch.
    fn bind_kinds(
        &self,
        expr: &CompiledExpr,
        required: &[LiteralWord],
    ) -> Lowering<PrefixCondition>;
}
