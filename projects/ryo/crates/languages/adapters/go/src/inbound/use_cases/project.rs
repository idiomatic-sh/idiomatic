//! The `project` use case module: reading Go manifests (`go.mod`, `go.work`) and cross-file imports.

#[cfg(test)]
pub(crate) mod fixtures;
pub(crate) mod use_case;
#[cfg(test)]
mod use_case_test;
