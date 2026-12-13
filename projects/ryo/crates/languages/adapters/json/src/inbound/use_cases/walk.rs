//! The per-file walk use case: JSON/JSONC syntax parsing, relation fillers, and tests.

pub(crate) mod service;
pub(crate) mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;
