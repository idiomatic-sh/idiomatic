//! Borrow a worker frame to prepare, reuse and release intermediate materializations.
pub mod interface;
#[cfg(test)]
mod interface_test;
pub mod types;
#[cfg(test)]
mod types_test;
