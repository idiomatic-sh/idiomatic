//! Concrete per-file project row buffer drained into a `RowWriter`.

pub mod factory;
pub mod interface;
mod schema;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
