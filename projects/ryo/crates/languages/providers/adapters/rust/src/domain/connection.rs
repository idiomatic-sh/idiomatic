//! UTF-8 source validation service preserving malformed byte widths for `ra_tree`.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
