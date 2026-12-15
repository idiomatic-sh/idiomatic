//! Projection of canonical Python compiler modes, without repeating directive parsing.
pub(super) use item::feature_flag;
pub(crate) mod constants;
pub(crate) mod factory;
mod item;

#[cfg(test)]
mod item_test;
