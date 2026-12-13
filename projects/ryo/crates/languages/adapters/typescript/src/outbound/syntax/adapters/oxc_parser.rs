//! The syntax port, implemented with `oxc_parser`.
//!
//! `OxcPasses.*` names are stable measurement identifiers shared with replay captures.
//! The `check_piggybacked_semantics` and `check_flow_passes` cases pin the paths.
//! The `check_root_prefix` case verifies the nesting of the corresponding spans.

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
