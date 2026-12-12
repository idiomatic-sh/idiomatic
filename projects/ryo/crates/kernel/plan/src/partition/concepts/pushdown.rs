//! Cut-boundary single-source selection pushdown from cross-file selects into file-local filters.

pub(crate) mod service;
#[cfg(test)]
mod service_test;
mod types;
