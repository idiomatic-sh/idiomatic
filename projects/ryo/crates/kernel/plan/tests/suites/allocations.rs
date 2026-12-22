//! Check storage costs of repeated statement sessions.
#[path = "arguments/allocations.rs"]
mod arguments;
#[path = "expansion/allocations.rs"]
mod expansion;
#[path = "operators/allocations.rs"]
mod operators;
#[path = "parsers/allocations.rs"]
mod parsers;
#[path = "passes/allocations.rs"]
mod passes;
#[path = "text_ops/allocations.rs"]
mod text_ops;
#[path = "typing_sessions/allocations.rs"]
mod typing_sessions;

#[path = "lower/allocations.rs"]
mod lower;

#[path = "typing/allocations.rs"]
mod typing;

#[path = "kind_check/allocations.rs"]
mod kind_check;

#[path = "partition/allocations.rs"]
mod partition;

#[path = "instruments/allocations.rs"]
mod instruments;

#[path = "statement_typing/allocations.rs"]
mod statement_typing;

#[path = "pattern_plan/allocations.rs"]
mod pattern_plan;
