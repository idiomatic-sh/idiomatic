//! Expansion of disjunctive `@pattern` bodies, inline `{ ... } | { ... }`, and `contains_self`.
pub(in crate::pattern_plan) mod schema;
#[cfg(test)]
mod schema_test;
