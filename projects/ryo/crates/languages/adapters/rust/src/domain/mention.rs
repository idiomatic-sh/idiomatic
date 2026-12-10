//! The language-owned `mention` named relation: identifiers written directly inside a macro call's
//! token tree.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
