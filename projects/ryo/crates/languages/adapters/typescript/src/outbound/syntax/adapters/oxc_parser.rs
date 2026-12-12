//! The syntax port, implemented with `oxc_parser`.

pub(crate) mod adapter;
mod arena;
mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
mod flow;
mod patterns;
mod projection;
mod schemas;
mod semantics;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
