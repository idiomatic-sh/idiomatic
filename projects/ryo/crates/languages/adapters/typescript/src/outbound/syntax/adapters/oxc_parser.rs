//! The syntax port, implemented with `oxc_parser`.
//!
//! `OxcPasses.*` names are stable measurement identifiers shared with replay captures.
//! The `check_piggybacked_semantics` and `check_flow_passes` cases pin the paths.
//! The `check_root_prefix` case verifies the nesting of the corresponding spans.

pub(crate) mod adapter;
pub(in crate::outbound::syntax) mod arena;
mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
pub(in crate::outbound::syntax) mod flow;
pub(in crate::outbound::syntax) mod patterns;
pub(in crate::outbound::syntax) mod projection;
mod schemas;
pub(in crate::outbound::syntax) mod semantics;
pub(crate) mod types;
pub(in crate::outbound::syntax) mod writer;

#[cfg(test)]
mod adapter_test;
