//! The rust domain's `attribute_paths` concept: the paths a file's attributes write, a meta's path node or a run of tokens in an
//! attribute's token tree, each with the name it is written as.

pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
