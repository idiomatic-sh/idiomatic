//! Parser session lending a live native syntax tree to a bound consumer.

#[cfg(any(test, feature = "testing"))]
pub mod contract;
pub mod interface;

#[cfg(test)]
mod interface_test;
