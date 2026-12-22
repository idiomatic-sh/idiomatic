//! Native contract registration.
#[path = "parse/contracts_suite.rs"]
mod parse;

#[path = "query_tokens/contracts_suite.rs"]
mod query_tokens;

#[path = "query_syntax/contracts_suite.rs"]
mod query_syntax;

#[path = "program_line/contracts_suite.rs"]
mod program_line;

#[path = "program_text/contracts_suite.rs"]
mod program_text;

#[path = "ryo_ql_syntax/contracts_suite.rs"]
mod ryo_ql_syntax;

#[path = "check/contracts_suite.rs"]
mod check;

#[path = "kind_conditions/contracts_suite.rs"]
mod kind_conditions;

#[path = "validation/contracts_suite.rs"]
mod validation;

#[path = "operation_shapes/contracts_suite.rs"]
mod operation_shapes;

#[path = "program/contracts_suite.rs"]
mod program;

#[path = "rooting/contracts_suite.rs"]
mod rooting;

#[path = "expanding/contracts_suite.rs"]
mod expanding;

#[path = "checking/contracts_suite.rs"]
mod checking;

#[path = "linking/contracts_suite.rs"]
mod linking;

#[path = "fragment_binding/contracts_suite.rs"]
mod fragment_binding;

#[path = "remapping/contracts_suite.rs"]
mod remapping;

#[path = "observation_inputs/contracts_suite.rs"]
mod observation_inputs;

#[path = "pattern/contract.rs"]
mod pattern;
