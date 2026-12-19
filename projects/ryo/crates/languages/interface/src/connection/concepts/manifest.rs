//! Shared project and manifest request, reader, resolution types, and `ProjectEngine`.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
