//! Per-file walk contract, fill macros, and `NumberedWalk`.

pub mod concepts;
pub(crate) mod constants;

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
