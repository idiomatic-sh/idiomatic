//! Register the syntax and parse allocation suites.
#[path = "parse/allocations_suite.rs"]
mod parse;
#[path = "ryo_ql_syntax/allocations_suite.rs"]
mod ryo_ql_syntax;

#[path = "query_tokens/allocations_suite.rs"]
mod query_tokens;

#[path = "query_syntax/allocations_suite.rs"]
mod query_syntax;

#[path = "program_line/allocations_suite.rs"]
mod program_line;

#[path = "program_text/allocations_suite.rs"]
mod program_text;

#[path = "check/allocations_suite.rs"]
mod check;

#[path = "kind_conditions/allocations_suite.rs"]
mod kind_conditions;

#[path = "validation/allocations_suite.rs"]
mod validation;

#[path = "operation_shapes/allocations_suite.rs"]
mod operation_shapes;

#[path = "program/allocations_suite.rs"]
mod program;

#[path = "rooting/allocations_suite.rs"]
mod rooting;

#[path = "expanding/allocations_suite.rs"]
mod expanding;

#[path = "checking/allocations_suite.rs"]
mod checking;

#[path = "linking/allocations_suite.rs"]
mod linking;

#[path = "fragment_binding/allocations_suite.rs"]
mod fragment_binding;

#[path = "remapping/allocations_suite.rs"]
mod remapping;

#[path = "observation_inputs/allocations_suite.rs"]
mod observation_inputs;

#[path = "pattern/allocations.rs"]
mod pattern;
