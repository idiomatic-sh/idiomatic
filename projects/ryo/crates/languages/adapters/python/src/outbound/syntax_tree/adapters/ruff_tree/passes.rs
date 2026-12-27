//! Secondary lazy analysis and zero-alloc traversal passes owned by `ruff_tree`.

pub(super) mod annotations;
pub(super) mod annotations_calls;
pub(super) mod binding_target;
pub(super) mod children;
pub(super) mod children_expr;
pub(super) mod dismantle;
pub(super) mod expr_key;
pub(super) mod facts;
pub(super) mod field_child;
pub(super) mod locate;
pub(super) mod semantic;
pub(super) mod semantic_arena;
pub(super) mod semantic_driver;
pub(super) mod semantic_expr;
pub(super) mod semantic_finalize;
pub(super) mod semantic_qual;
pub(super) mod semantic_targets;
#[cfg(test)]
mod semantic_test;
pub(super) mod semantic_types;
pub(super) mod semantic_visit;
pub(super) mod symtable_check;
pub(super) mod symtable_decls;
pub(super) mod token_masks;
pub(super) mod tokens;
pub(super) mod tokens_index;
pub(super) mod walk;
#[cfg(test)]
mod walk_test;
