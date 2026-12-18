//! Binary wire codec for [`PreparedStepSnapshot`] and [`ScalarSnapshot`].

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
