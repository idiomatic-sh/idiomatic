//! The go domain's `slots` concept: what an identifier is where it stands: a name it declares, a use of one, or neither, and so
//! whether it is a reference.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
