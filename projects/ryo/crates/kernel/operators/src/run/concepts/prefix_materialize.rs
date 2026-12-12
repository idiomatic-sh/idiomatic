//! Lazy on-demand materialization of prefix-matched tree positions into `S::Table`.

pub(crate) mod service;
#[cfg(test)]
mod service_test;
