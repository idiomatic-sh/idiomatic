//! Per-file evaluation driver, project layout population, and cross-file carry flushing.

pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
