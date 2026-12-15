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
