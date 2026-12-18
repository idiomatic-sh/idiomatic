//! Binary wire codec for [`TreePatternSnapshot`] and nested prefix conditions.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
