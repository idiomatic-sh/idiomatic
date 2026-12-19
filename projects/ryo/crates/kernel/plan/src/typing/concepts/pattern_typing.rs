//! Typing for regex-backed source occurrence (`source-matches`) and text replacement (`replace`) calls.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
