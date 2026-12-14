//! Call operator dispatch plus set, antijoin, as-of, ordered-match, and join typing.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
