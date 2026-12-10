//! Crate-private typed checking run only by `Lower::judge`.

pub(crate) mod concepts;
pub(crate) mod constants;
pub(crate) mod errors;
#[cfg(test)]
mod errors_test;
/// Internal typing interface.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
