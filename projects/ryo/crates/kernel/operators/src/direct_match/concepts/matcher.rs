//! Zero-alloc flat-slab direct-pull structural matcher.

mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;

pub(crate) use self::service::local as local_eval;
