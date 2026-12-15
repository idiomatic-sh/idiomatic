//! The job scheduling port, implemented with rayon.

mod adapter;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
