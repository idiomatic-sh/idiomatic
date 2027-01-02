//! Language-neutral lexical scope contract, schemas, tag constants, and test-only fake.

pub mod constants;
pub mod interface;
#[cfg(any(test, feature = "testing"))]
pub mod interface_test;
pub mod schema;
