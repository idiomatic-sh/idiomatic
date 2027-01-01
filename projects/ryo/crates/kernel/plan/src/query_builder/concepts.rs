//! Internal sub-concepts for the typed Query Builder.

/// Lowering and verification sub-concept.
pub mod builder;
/// Iterative `Clone` and `Drop` implementations for recursive query-builder anchor shapes.
mod lifecycle;
/// Strictly zero-allocation iterative `Drop` implementations for recursive expression and predicate trees.
mod lifecycle_drop;
/// Iterative `Clone` implementations for recursive expression and predicate types.
mod lifecycle_exprs;
/// Frame types supporting iterative `Clone` and `Drop` on recursive query-builder AST types.
mod lifecycle_frames;
