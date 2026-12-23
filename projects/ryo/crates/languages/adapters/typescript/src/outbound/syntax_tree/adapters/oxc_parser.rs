//! The port implementation for `oxc_parser`.
mod adapter;
#[cfg(test)]
mod adapter_test;
mod binding_writer;
mod constants;
pub(crate) mod factory;
mod flow_writer;
mod grammar_writer;
mod pattern_writer;
mod schemas;
mod types;
