//! Worker-owned file bytes, capture paths, symbols, and syntax rendering.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
#[cfg(test)]
mod types_test;
