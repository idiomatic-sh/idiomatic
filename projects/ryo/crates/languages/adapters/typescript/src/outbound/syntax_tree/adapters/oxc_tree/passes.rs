//! Borrowed lazy fact and child-enumeration passes over a live Oxc AST arena.

pub(super) mod child_emit;
pub(super) mod child_stmt;
pub(super) mod children;
pub(super) mod expressions;
pub(super) mod expressions_key;
pub(super) mod facts;
pub(super) mod flow;
pub(super) mod flow_cleanup;
pub(super) mod js_children;
pub(super) mod jsx_children;
pub(super) mod patterns;
pub(super) mod semantics;
pub(super) mod semantics_locate;
pub(super) mod single_child;
pub(super) mod token_mask;
pub(super) mod tokens;
pub(super) mod tokens_scan;
pub(super) mod ts_decl_children;
pub(super) mod ts_type_children;
pub(super) mod walk;
