//! Per-file project population (`ProjectPopulation`, `ProjectTables`) and closed population
//! retention (`ClosedPopulations`).

pub mod schema;
#[cfg(test)]
mod schema_test;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
