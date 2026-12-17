//! Compact column word representations (`Constant`, `Sequence`, `Byte`, `Short`, `Int`, `Full`).

pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
