//! The `scheduler` outbound port: dispatches numbered jobs across worker threads and onto the
//! pool's owner thread.

pub(crate) mod adapters;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
