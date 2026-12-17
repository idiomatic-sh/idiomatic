//! Per-file project population (`ProjectPopulation`, `ProjectTablesServicePort`) and closed population
//! retention (`ClosedPopulations`).

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
