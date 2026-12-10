//! The `walk` use case: per-file Markdown tree building and catalog relation fillers.

pub(crate) mod service;
pub(crate) mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod use_case_test;
