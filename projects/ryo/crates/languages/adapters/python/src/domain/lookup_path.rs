//! The lookup path of each read or deletion: the namespaces Python looks the name up in, nearest first.
pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
mod types;

#[cfg(test)]
mod service_test;
