//! Single-pass kind-dispatched evaluation of compiled syntax prefix matchers directly over `FileTree` CSR.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
mod types;
