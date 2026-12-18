//! Binary wire codec for [`PreparedSnapshot`].

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
