//! The typescript domain's `name_facts` concept: names, bindings, parameters, and heritage.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
