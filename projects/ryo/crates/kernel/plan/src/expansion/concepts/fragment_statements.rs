//! Lowering of `let` bindings, `select` queries, operator calls, and fragments.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
