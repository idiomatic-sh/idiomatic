//! Fallback query-headings adapter verifying non-blank queries and returning no headings.

mod adapter;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
