//! The rust domain's `link_state` concept: what the language hands from its resolving of the project to the readers of the manifests' relations.

pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
