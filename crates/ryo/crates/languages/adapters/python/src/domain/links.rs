//! The python domain's `links` concept: which file of the repository each import of a file names, from the imports the parse noted of
//! each file and the packages the manifests declared.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
