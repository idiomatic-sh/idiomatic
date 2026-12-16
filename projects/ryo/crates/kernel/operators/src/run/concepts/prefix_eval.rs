//! Single-pass kind-dispatched evaluation of compiled syntax prefix matchers directly over `FileTree` CSR.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
mod types;

#[cfg(test)]
mod types_test;
