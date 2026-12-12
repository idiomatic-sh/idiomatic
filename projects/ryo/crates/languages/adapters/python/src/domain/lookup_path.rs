//! The lookup path of each read or deletion: the namespaces Python looks the name up in, nearest first.
pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
