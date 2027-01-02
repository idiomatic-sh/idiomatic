//! Stateless `&self` parser port contracts, session binding context, and shared contract verification suite.

pub mod interface;
#[cfg(any(test, feature = "testing"))]
pub mod interface_test;
pub mod types;
