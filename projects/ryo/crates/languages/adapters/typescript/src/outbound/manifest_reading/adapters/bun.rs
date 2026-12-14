//! Catalogs in the root package.json, as Bun writes them.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod schemas;
#[cfg(test)]
mod schemas_test;
