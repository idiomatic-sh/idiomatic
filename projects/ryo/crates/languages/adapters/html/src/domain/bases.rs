//! The `bases` domain concept: resolving document URLs against `<base href>` or the file path.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
