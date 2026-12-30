//! Zero-alloc flat-slab direct-pull structural matcher.

mod constants;
pub mod factory;
pub mod interface;
mod schema;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
