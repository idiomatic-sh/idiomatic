//! Starlark AST parsing, library DAG ordering, prelude caching, and module evaluation.

/// Module evaluation, frozen prelude cache, and parameter injection.
pub(crate) mod eval;
/// Library AST parsing and iterative topological ordering.
pub(crate) mod graph;
