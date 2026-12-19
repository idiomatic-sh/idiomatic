//! Lossless tree writing over parser events with gap tokenization and UTF-8 prefix slicing.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
