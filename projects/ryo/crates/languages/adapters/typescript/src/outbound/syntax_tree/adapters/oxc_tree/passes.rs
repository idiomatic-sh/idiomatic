//! Borrowed lazy fact and child-enumeration passes over a live Oxc AST arena.

pub(super) mod children;
pub(super) mod expressions;
pub(super) mod flow;
pub(super) mod patterns;
pub(super) mod semantics;
pub(super) mod tokens;
pub(super) mod ts_children;
