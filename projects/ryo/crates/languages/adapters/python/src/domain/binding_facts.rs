//! The python domain's `binding_facts` concept: the rows of the relations that state what a file does with its names in
//! evaluation order (binding events, reads, uses and shadows), written from the model's flow part.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
