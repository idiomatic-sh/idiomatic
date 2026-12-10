//! The `scheduler` outbound port: dispatches numbered jobs across worker threads and onto the
//! pool's owner thread.

pub(crate) mod adapters;
pub mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
pub mod types;

#[cfg(test)]
pub(crate) mod fixtures;
