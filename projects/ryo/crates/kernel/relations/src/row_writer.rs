//! A typed row sink and its location-aware partial records.

pub mod constants;
pub mod interface;
pub mod service;
pub mod types;

#[cfg(test)]
mod interface_test;

#[cfg(test)]
mod types_test;

#[cfg(test)]
mod service_test;
