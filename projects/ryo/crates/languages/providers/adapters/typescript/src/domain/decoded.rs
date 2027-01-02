//! IEEE-754 binary64 literal exactness verification for TypeScript numeric literals.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
mod types;
