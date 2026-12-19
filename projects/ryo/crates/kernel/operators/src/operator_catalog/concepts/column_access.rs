//! Borrow columns from the selected table without constructing another reader.
pub(crate) mod interface;
#[cfg(test)]
mod interface_test;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
