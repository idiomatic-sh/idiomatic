//! Worker-local store (`Store<P, I>`).

pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
