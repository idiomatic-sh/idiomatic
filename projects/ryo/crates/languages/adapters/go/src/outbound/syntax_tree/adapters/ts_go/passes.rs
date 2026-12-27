//! Pure Go syntax, lexical, import-qualification, and scope-binding analysis passes.

pub(super) mod bindings;
pub(super) mod bindings_scope;
pub(super) mod children;
pub(super) mod go_scope;
pub(super) mod literals;
pub(super) mod qualified;
pub(super) mod scanner;
pub(super) mod tokens;
pub(super) mod walk;
