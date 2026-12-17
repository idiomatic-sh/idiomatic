//! The language-owned `mention` named relation: identifiers written directly inside a macro call's
//! token tree.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
