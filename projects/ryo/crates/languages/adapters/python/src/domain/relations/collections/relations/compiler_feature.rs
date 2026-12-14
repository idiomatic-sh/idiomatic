//! Projection of canonical Python compiler modes, without repeating directive parsing.
pub(crate) mod constants;
pub(crate) mod factory;
mod item;

pub(super) use item::feature_flag;

#[cfg(test)]
mod item_test;
