//! The junit port, implemented as a zero-dependency XML reader.

pub(crate) mod adapter;
mod constants;
mod scanner;
mod schemas;

#[cfg(test)]
mod adapter_test;
