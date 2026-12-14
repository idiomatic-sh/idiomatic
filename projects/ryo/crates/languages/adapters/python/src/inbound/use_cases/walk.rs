//! The `walk` use case: one pass per file writing the tree and filling catalog and named relations.

mod constants;
pub(crate) mod factory;
#[macro_use]
pub(crate) mod readers;
pub(crate) mod use_case;

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod use_case_test;
