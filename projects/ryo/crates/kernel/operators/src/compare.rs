//! Stage-2 multi-file / hosted-relation comparison engine and Stage-1 summary extraction.

pub mod errors;
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
