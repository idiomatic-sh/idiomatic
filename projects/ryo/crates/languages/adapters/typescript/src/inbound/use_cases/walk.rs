//! The typescript language's `walk` use case.

pub(crate) mod factory;
#[macro_use]
pub(crate) mod readers;
mod use_case;

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod use_case_test;
