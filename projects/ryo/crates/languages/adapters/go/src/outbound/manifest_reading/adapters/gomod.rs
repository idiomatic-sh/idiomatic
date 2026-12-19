//! The manifest reading port, implemented with the line grammar of `go.mod` and `go.work`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod types;

#[cfg(test)]
mod adapter_test;
