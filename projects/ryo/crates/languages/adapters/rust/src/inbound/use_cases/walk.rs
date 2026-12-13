//! The per-file walk use case: syntax parsing, tape replay, relation fillers, and tests.

pub(crate) mod readers;
mod service;
pub(crate) mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod service_test;
#[cfg(test)]
mod use_case_test;
