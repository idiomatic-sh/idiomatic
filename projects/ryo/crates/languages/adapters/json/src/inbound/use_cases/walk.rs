//! The per-file walk use case: JSON/JSONC syntax parsing, relation fillers, and tests.

#[macro_use]
pub(crate) mod readers;
mod use_case;

pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;
