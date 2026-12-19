//! Reachability compaction, associative grouping, and lazy path compilation.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;

mod types;
