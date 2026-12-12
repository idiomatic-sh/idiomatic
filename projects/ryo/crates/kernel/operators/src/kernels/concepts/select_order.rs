//! Join and paired-operator input evaluation ordering for short-circuiting before unfilled scans.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
