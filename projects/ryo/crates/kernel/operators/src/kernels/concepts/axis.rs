//! Hierarchy axis traversal over native syntax trees and materialized edge rows.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
