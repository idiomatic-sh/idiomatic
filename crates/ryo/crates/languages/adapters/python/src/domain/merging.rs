//! The python domain's `merging` concept: the manifests of one directory are one package, whatever tools wrote them.

pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
