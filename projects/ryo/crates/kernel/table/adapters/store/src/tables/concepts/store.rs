//! Worker-local store (`Store<P, I>`).

pub mod factory;
pub mod interface;
mod service;

#[cfg(test)]
mod service_test;
