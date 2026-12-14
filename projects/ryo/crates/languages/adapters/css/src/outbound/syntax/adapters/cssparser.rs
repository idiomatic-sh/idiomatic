//! The syntax port, implemented with `cssparser`.

mod adapter;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
mod types;
mod walk;
mod writer;

#[cfg(test)]
mod adapter_test;
