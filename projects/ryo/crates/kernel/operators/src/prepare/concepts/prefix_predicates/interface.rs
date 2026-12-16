//! Mandatory syntax kinds and residual predicates for direct matchers.
use crate::compare::types::LiteralWord;
use crate::compare::types::Scalar;
use crate::prepare::concepts::prefix::schema::CompiledExpr;
use crate::prepare::concepts::prefix::schema::{PrefixColMap, PrefixCompiler};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::PrefixCondition;
use crate::prepare::concepts::prefix::types::{PrefixPredicateId, PrefixReg};
use regex::bytes::Regex;
use ryo_symbols::intern::types::Dictionary;
use ryo_tree::tree_read::types::Presence;

/// Resolve a direct predicate against the finite set of eligible syntax kinds.
pub trait PrefixPredicatesServicePort {
    /// Compile one register's condition, preserving fault-sensitive text filters.
    fn compile_register(
        &self,
        scalar: &Scalar,
        target_reg: PrefixReg,
        cols: PrefixColMap<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
        preserve_fault_shape: Presence,
    ) -> Lowering<CompiledExpr>;
    /// Reuse an existing span pattern whenever its expression is already interned.
    fn intern_span_regex(
        &self,
        compiler: &mut PrefixCompiler,
        regex: &Regex,
    ) -> Lowering<PrefixPredicateId>;
    /// Retain only the checks not already proved by kind dispatch.
    fn bind_kinds(
        &self,
        expr: &CompiledExpr,
        required: &[LiteralWord],
    ) -> Lowering<PrefixCondition>;
}
