//! Carry reusable file buffers and their reset policy across worker calls.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
