//! Parser session lending a live native syntax tree to a bound consumer.

#[cfg(any(test, feature = "testing"))]
mod constants;
#[cfg(any(test, feature = "testing"))]
mod constants_test;
pub mod interface;
#[cfg(test)]
mod interface_test;
mod schema;
#[cfg(any(test, feature = "testing"))]
pub mod schema_test;
pub mod types;
#[cfg(any(test, feature = "testing"))]
mod types_test;
