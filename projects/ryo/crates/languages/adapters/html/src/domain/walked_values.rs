//! The `walked_values` domain concept: classifying walked HTML DOM elements into sections, labels, URL references, and prose runs.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
