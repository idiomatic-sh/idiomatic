//! The python domain's `unresolved_names` concept: the names a file writes, as rows hold them: dotted paths, the values of strings, annotations and assignments, and the reasons a name cannot be resolved statically.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
