//! Copy column cursors and threshold-triggered translation caches for lent columns.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;

pub(crate) use service::{new_cache, population_at, translate_node, wrap};
