//! The `ruff_python_parser` syntax adapter.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod annotation;
mod constants;
mod declaration;
mod embedded;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod future;
mod lexical;
mod options;
mod schemas;
#[cfg(test)]
mod schemas_test;
mod scopes;
mod types;
mod walk;
mod writer;
