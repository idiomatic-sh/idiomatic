//! Internal sub-concepts for the typed Query Builder.

/// Lowering and verification sub-concept.
pub mod builder;
/// Iterative `Clone` and `Drop` implementations for recursive query-builder AST types.
mod lifecycle;
/// Frame types supporting iterative `Clone` and `Drop` on recursive query-builder AST types.
mod lifecycle_frames;
