//! Fallback refusal adapter always returning `Refusal::Unspanned`.

mod adapter;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
