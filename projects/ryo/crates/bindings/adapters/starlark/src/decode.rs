//! Starlark value decoders translating prelude dicts into typed `ryo::query` specifications.

/// Low-level Starlark value extractors and closed scalar enum decoders.
pub(crate) mod atoms;
/// Iterative Stage-2 `ComparePredSpec` and `CompareClauseSpec` decoders.
pub(crate) mod compare;
/// Iterative Stage-2 `CompareValueExpr` decoder.
pub(crate) mod compare_value;
/// Iterative Stage-1 `FactExpr`, `FactSeries`, `FactCondition`, and `FactDisjunction` decoders.
pub(crate) mod expr;
/// Top-level `QuerySpec`, `ExtractClauseSpec`, and `MultiQuerySpec` decoders.
pub(crate) mod pack;
/// Iterative nested `Shape`, `ContextEdge`, and `LineEdge` decoder.
pub(crate) mod shape;
/// Flat decoders for file filters, inline tests, paths, keys, extents, and suppressions.
pub(crate) mod tests_spec;
