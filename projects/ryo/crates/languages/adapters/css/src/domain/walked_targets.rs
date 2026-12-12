//! The `walked_targets` domain concept: resolving `@import` and `url()` target tokens and their owners.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
