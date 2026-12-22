#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod factory;

#[cfg(test)]
mod cases;
#[cfg(test)]
mod cases_test;
pub mod check;
pub mod checking;
pub mod expanding;
pub mod fragment_binding;
pub mod kind_conditions;
pub mod linking;
pub mod observation_inputs;
pub mod operation_shapes;
pub mod parse;
pub mod pattern;
pub mod program;
pub mod program_line;
pub mod program_text;
pub mod query_syntax;
pub mod query_tokens;
pub mod remapping;
pub mod rooting;
pub mod ryo_ql_syntax;
pub mod validation;
