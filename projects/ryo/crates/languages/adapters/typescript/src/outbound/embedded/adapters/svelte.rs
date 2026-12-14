//! The svelte adapter: the instance and module `<script>` blocks of a `.svelte` file.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
