//! Scans a "file" and writes one answer row per match through the store it is handed.
//! Depends on `table` only. Three shapes of the same service, side by side.

pub mod a_generic;
pub mod b_env;
pub mod c_dyn;
pub mod ports;

#[cfg(test)]
mod fixtures;

pub use ports::{Findings, Matcher, Screen};
