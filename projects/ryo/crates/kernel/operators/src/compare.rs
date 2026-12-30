//! Stage-2 multi-file / hosted-relation comparison engine and Stage-1 summary extraction.

pub mod concepts;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
