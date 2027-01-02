//! Read-only native syntax tree fact view.

pub mod interface;
#[cfg(any(test, feature = "testing"))]
pub mod interface_test;
pub mod schema;
#[cfg(any(test, feature = "testing"))]
pub mod schema_test;
