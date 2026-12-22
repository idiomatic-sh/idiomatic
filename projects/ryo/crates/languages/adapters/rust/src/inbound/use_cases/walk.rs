//! The per-file walk use case: syntax parsing, file publication, relation fillers, and tests.

pub(crate) mod factory;
#[macro_use]
pub(crate) mod readers;
mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;
