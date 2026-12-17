//! Python-owned `indent-region` named file relation.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
mod types;

#[cfg(test)]
mod service_test;
