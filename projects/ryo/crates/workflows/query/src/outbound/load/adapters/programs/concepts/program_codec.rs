//! Binary wire codec for [`ProgramsSnapshot`].

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(in crate::outbound::load::adapters::programs) mod types;
#[cfg(test)]
mod types_test;
