//! `ryo_programs::load::interface::LoadServicePort` adapter with optional fail-closed on-disk `.ryopack` rule-pack caching.

mod adapter;
pub(in crate::outbound::load) mod concepts;
mod constants;
pub(crate) mod factory;
mod schemas;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
