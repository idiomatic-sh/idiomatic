//! Borrow a worker frame to prepare, reuse and release intermediate materializations.
pub mod interface;
#[cfg(test)]
mod interface_test;
mod schema;
#[cfg(test)]
mod schema_test;
pub mod types;
