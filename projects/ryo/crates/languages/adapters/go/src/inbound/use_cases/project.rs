//! The `project` use case module: reading Go manifests (`go.mod`, `go.work`) and cross-file imports.

pub(crate) mod factory;
#[cfg(test)]
mod fixtures;
mod use_case;
#[cfg(test)]
mod use_case_test;
