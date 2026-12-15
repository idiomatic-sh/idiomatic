//! Standard format-specification recognition, independent of any lint policy or value type.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

pub(crate) mod constants;

#[cfg(test)]
mod service_test;
