//! The syntax port, implemented with `oxc_parser`.
//!
//! `OxcPasses.*` names are stable measurement identifiers shared with replay captures.
//! The provider wiring tests pin their full paths and nesting across the six passes.

pub(crate) mod adapter;
pub(crate) mod arena;
mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
pub(crate) mod flow;
pub(crate) mod patterns;
pub(crate) mod projection;
mod schemas;
pub(crate) mod semantics;
pub(crate) mod types;
pub(crate) mod writer;

#[cfg(test)]
mod adapter_test;
