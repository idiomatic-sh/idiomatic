//! The `walk` use case: per-file Markdown tree building and catalog relation fillers.

#[macro_use]
pub(crate) mod readers;
mod use_case;

pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod use_case_test;
