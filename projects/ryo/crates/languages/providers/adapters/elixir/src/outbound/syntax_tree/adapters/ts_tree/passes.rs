//! Lazy semantic, token, and node-local fact passes for the pure-Rust Elixir adapter.

pub(super) mod bindings;
pub(super) mod bindings_forms;
pub(super) mod expr_key;
pub(super) mod facts;
pub(super) mod fast_facts;
pub(super) mod qualified;
pub(super) mod tokens;

#[cfg(test)]
mod adapter_probe_test;
