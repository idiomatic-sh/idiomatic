//! The syntax port, implemented with `cssparser`.

pub(crate) mod adapter;
pub(crate) mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
pub(crate) mod types;
mod walk;
pub(crate) mod writer;

#[cfg(test)]
mod adapter_test;
