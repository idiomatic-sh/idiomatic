//! The `names` part of the model: the names of one file, interned, with what the language's builtins say of each.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
