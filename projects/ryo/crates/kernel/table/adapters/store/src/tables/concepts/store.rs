//! Worker-local store (`Store<P, I>`).

pub(crate) mod interface;
pub mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
