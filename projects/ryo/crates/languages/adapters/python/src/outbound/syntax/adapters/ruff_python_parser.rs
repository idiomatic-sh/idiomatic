//! The `ruff_python_parser` syntax adapter.

pub(crate) mod adapter;
#[cfg(test)]
mod adapter_test;
mod annotation;
pub(crate) mod composition;
mod constants;
mod declaration;
mod embedded;
#[cfg(test)]
pub(crate) mod fixtures;
mod future;
mod lexical;
mod options;
mod schemas;
#[cfg(test)]
mod schemas_test;
mod scopes;
pub(crate) mod types;
mod walk;
mod writer;
