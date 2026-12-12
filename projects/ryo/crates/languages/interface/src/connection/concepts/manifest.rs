//! Shared project and manifest request, reader, resolution types, and `ProjectEngine`.

pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
