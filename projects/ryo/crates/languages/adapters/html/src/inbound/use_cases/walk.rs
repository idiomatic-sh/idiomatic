//! The `walk` use case module of the html language.

pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
#[macro_use]
pub(crate) mod readers;
mod use_case;

#[cfg(test)]
mod use_case_test;
