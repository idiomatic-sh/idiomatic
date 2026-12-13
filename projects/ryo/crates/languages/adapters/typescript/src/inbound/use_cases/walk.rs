//! The typescript language's `walk` use case.

pub(crate) mod readers;
mod service;
pub(crate) mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;
