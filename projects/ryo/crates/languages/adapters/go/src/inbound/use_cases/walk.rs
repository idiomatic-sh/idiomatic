//! The `walk` use case module: per-file parsing, tree writing, field classification, and relation filling.

pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
#[macro_use]
pub(crate) mod readers;
pub(crate) mod use_case;
#[cfg(test)]
mod use_case_test;
