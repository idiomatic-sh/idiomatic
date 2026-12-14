//! The syntax port, implemented with `oxc_parser`.

mod adapter;
mod arena;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod flow;
mod patterns;
mod projection;
mod schemas;
mod semantics;
mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
