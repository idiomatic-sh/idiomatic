//! Hierarchy axis traversal over native syntax trees and materialized edge rows.
pub mod factory;
pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
