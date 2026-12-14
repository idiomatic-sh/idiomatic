//! The per-file walk use case: syntax parsing, tape replay, relation fillers, and tests.

pub(crate) mod factory;
#[macro_use]
pub(crate) mod readers;
pub(crate) mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;
