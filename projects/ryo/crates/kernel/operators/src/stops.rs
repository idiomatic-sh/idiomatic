/// Scoped stop checks for the active file.
pub mod concepts;
mod constants;
/// Bind the worker’s scalar selection and prefix matcher.
pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
