//! The syntax port, implemented with `oxc_parser`.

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
