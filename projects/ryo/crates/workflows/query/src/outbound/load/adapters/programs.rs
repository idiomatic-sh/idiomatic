//! `ryo_programs::Load` adapter with optional fail-closed on-disk `.ryopack` rule-pack caching.

pub(crate) mod adapter;
pub(in crate::outbound::load) mod concepts;
mod constants;
pub(in crate::outbound::load) mod schemas;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
