//! The python domain's `keyed_rows` concept: of the relations the semantic model answers, the rows that hold one key (a scope's
//! own row, the reference or the static resolution at one name, the reads of one name, the shadows of one binding), written
//! from the model without walking the file.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
