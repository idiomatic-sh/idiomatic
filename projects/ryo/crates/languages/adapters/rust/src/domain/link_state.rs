//! The rust domain's `link_state` concept: what the language hands from its resolving of the project to the readers of the manifests' relations.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
