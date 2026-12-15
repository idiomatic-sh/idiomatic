//! Scheduler-backed `CrossFileSpread` adapter bridging `SchedulerOutboundPort` to
//! `ryo_engine::CrossFileSpread`.

pub mod constants;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
