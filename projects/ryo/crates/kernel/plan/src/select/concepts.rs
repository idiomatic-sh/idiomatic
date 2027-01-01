//! Internal sub-concepts of `select`.

/// Branch grafting service and fluent `Branch` / `WrapperStep` builders.
pub mod branch;
/// Scalar expression and condition service and fluent `Expr` / `Cond` / `Flow` builders.
pub mod expr;
/// Iterative single-file and multi-file selector arena lowering engine.
pub mod lower;
