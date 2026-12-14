//! The `walked_targets` domain concept: resolving `@import` and `url()` target tokens and their owners.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
