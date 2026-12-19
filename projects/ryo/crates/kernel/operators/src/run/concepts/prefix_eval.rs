//! Single-pass kind-dispatched evaluation of compiled syntax prefix matchers directly over `FileTree` CSR.

pub mod factory;
pub mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
mod types;

#[cfg(test)]
mod types_test;
