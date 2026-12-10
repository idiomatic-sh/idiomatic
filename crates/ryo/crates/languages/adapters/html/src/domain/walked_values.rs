//! The `walked_values` domain concept: classifying walked HTML DOM elements into sections, labels, URL references, and prose runs.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
