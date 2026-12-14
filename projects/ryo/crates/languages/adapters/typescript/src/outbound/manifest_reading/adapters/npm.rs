//! Package.json dependencies and workspaces, as npm and Yarn write them.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod schemas;
#[cfg(test)]
mod schemas_test;
