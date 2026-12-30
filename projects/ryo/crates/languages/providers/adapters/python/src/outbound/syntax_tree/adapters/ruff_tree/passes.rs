//! Secondary lazy analysis and zero-alloc traversal passes owned by `ruff_tree`.

#[cfg(test)]
mod adapter_probe_test;
pub(super) mod annotations;
pub(super) mod annotations_calls;
pub(super) mod annotations_parse;
pub(super) mod annotations_stmts;
pub(super) mod binding_target;
pub(super) mod binding_target_collect;
pub(super) mod binding_target_storage;
pub(super) mod children;
pub(super) mod children_expr;
pub(super) mod children_expr_emit;
pub(super) mod dismantle;
pub(super) mod expr_key;
pub(super) mod facts;
pub(super) mod facts_bigint;
pub(super) mod facts_bigint_ops;
pub(super) mod facts_bigint_pow;
pub(super) mod facts_constant;
pub(super) mod facts_constant_arith;
pub(super) mod facts_constant_encode;
pub(super) mod facts_numeric;
pub(super) mod facts_purity;
pub(super) mod field_child;
pub(super) mod locate;
pub(super) mod locate_child_index;
pub(super) mod reader_dispatch;
pub(super) mod reader_facts;
pub(super) mod semantic;
pub(super) mod semantic_arena;
pub(super) mod semantic_arena_resolve;
pub(super) mod semantic_driver;
pub(super) mod semantic_expr;
pub(super) mod semantic_expr_params;
pub(super) mod semantic_expr_queue;
pub(super) mod semantic_finalize;
#[cfg(test)]
mod semantic_hardening_test;
pub(super) mod semantic_qual;
#[cfg(test)]
mod semantic_round2_test;
#[cfg(test)]
mod semantic_round3_codex_test;
#[cfg(test)]
mod semantic_round3_test;
#[cfg(test)]
mod semantic_round4_codex_test;
#[cfg(test)]
mod semantic_round6_codex_test;
pub(super) mod semantic_targets;
#[cfg(test)]
mod semantic_test;
pub(super) mod semantic_types;
pub(super) mod semantic_visit;
pub(super) mod semantic_visit_control;
pub(super) mod semantic_visit_imports;
pub(super) mod storage;
pub(super) mod symtable_check;
pub(super) mod symtable_check_expr;
pub(super) mod symtable_decls;
pub(super) mod token_masks;
pub(super) mod tokens;
pub(super) mod tokens_index;
#[cfg(test)]
mod tokens_test;
pub(super) mod walk;
#[cfg(test)]
mod walk_test;
