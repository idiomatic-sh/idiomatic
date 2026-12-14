//! Typing for regex-backed source occurrence (`source-matches`) and text replacement (`replace`) calls.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
