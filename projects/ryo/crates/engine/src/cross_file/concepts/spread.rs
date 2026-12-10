//! Cross-file shard spreading contract, opaque job batch handles, and serial default service.

pub mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
