//! Per-file project population (`ProjectPopulation`, `ProjectTables`) and closed population
//! retention (`ClosedPopulations`).

pub(crate) mod factory;
pub mod interface;
pub mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
