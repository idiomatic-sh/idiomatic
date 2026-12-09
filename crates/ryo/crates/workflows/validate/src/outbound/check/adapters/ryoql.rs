//! The `check` port, implemented over RyoQL's `Check`.

pub(crate) mod adapter;
mod constants;
pub(crate) mod types;

#[cfg(test)]
mod adapter_test;
