//! Pack compiler lowering `MatchPlan` packs into `DirectProgram`.

mod constants;
pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
mod types;
