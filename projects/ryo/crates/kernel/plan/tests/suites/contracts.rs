//! Register contract test suites for `ryo_plan`.

#[path = "arguments/contract.rs"]
mod arguments;
#[path = "expansion/contract.rs"]
mod expansion;
#[path = "instruments/contracts_suite.rs"]
mod instruments;
#[path = "operators/contract.rs"]
mod operators;
#[path = "parsers/contract.rs"]
mod parsers;
#[path = "passes/contract.rs"]
mod passes;
#[path = "text_ops/contract.rs"]
mod text_ops;
#[path = "typing_sessions/contract.rs"]
mod typing_sessions;

#[path = "lower/contract.rs"]
mod lower;

#[path = "typing/contract.rs"]
mod typing;

#[path = "kind_check/contract.rs"]
mod kind_check;

#[path = "partition/contract.rs"]
mod partition;

#[path = "statement_typing/contract.rs"]
mod statement_typing;

#[path = "pattern_plan/contract.rs"]
mod pattern_plan;
