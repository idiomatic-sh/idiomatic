//! The vue adapter: the `<script>` and `<script setup>` blocks of a `.vue` file.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
