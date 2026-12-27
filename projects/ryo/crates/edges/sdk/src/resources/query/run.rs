//! `query run` SDK entry composing sealed single-file, parallel/cached, and multi-file query execution.

pub(crate) mod compile;
pub(crate) mod composition;
pub(crate) mod entry;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod multi_types;
pub(crate) mod schemas;
pub(crate) mod stream_types;
pub(crate) mod types;

#[cfg(test)]
mod composition_test;
#[cfg(test)]
mod entry_test;
#[cfg(test)]
mod multi_file_round4_test;
#[cfg(test)]
mod multi_file_test;
#[cfg(test)]
mod stream_test;
#[cfg(test)]
mod test_provider;
