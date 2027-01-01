//! Internal contract lowering opaque fluent `Cond` handles into `FactCondition`.

use crate::query_builder::types::FactCondition;
use crate::select::types::Cond;

/// Lower an opaque fluent [`Cond`] into its canonical [`FactCondition`].
pub trait ExprServicePort {
    /// Convert `cond` into its canonical `FactCondition`.
    fn into_condition(&self, cond: Cond) -> FactCondition;
}
