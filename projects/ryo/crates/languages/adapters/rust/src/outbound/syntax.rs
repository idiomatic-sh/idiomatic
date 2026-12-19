//! The parser worker lends its configured adapter to one engine writer at a time.

pub(crate) mod adapters;
pub(crate) mod interface;

#[cfg(test)]
pub(crate) mod fixtures;
