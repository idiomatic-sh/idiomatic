//! Null findings store adapter that always reads empty and discards keeps.

mod adapter;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
