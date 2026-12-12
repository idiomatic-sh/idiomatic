//! Worker-local lazy compilation cache and stack-inline cursors for `Select` execution.
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
