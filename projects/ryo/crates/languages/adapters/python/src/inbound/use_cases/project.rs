//! The `project` use case: manifest reading, cross-file links, module identity, and namespace membership.

pub(crate) mod factory;
pub(crate) mod service;
mod use_case;

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod use_case_test;
