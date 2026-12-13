//! Binary wire codec for [`ryo_programs::ProgramsSnapshot`].

pub(crate) mod service;
pub(in crate::outbound::load::adapters::programs) mod types;

#[cfg(test)]
mod types_test;
