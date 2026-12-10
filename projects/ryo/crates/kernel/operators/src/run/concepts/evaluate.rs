//! Evaluate a demanded operator node and pull upstream producers on first use.
pub(crate) mod service;
#[cfg(test)]
mod service_test;
