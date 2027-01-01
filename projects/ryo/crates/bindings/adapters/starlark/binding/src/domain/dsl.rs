//! Pure Starlark-free query-DSL evaluation domain concept.

pub(crate) mod concepts;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
