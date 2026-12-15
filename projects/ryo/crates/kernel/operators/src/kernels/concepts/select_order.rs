//! Join and paired-operator input evaluation ordering for short-circuiting before unfilled scans.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
