//! Private zero-copy fact extraction and traversal passes for `ra_tree`.

#[cfg(test)]
mod adapter_probe_test;
pub(super) mod binding_syntax;
pub(super) mod bindings;
pub(super) mod bindings_work;
pub(super) mod comments;
pub(super) mod decorations;
pub(super) mod directives;
pub(super) mod expressions;
pub(super) mod literals;
pub(super) mod qualified;
pub(super) mod qualified_resolve;
#[cfg(test)]
mod semantic_test;
pub(super) mod traversal;
pub(super) mod walk_helpers;
pub(super) mod walk_open;
