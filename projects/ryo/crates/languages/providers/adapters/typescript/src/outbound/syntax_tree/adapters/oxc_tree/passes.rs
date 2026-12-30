//! Borrowed lazy fact and child-enumeration passes over a live Oxc AST arena.

#[cfg(test)]
pub(super) mod adapter_probe_test;
#[cfg(test)]
mod adapter_regressions_test;
#[cfg(test)]
mod adapter_round2_test;
#[cfg(test)]
mod adapter_round3_matrix_test;
#[cfg(test)]
mod adapter_round3_test;
#[cfg(test)]
mod adapter_round4_r2_test;
#[cfg(test)]
mod adapter_round4_r4_test;
pub(super) mod binding_nodes;
pub(super) mod child_emit;
pub(super) mod child_stmt;
pub(super) mod children;
pub(super) mod early_syntax;
pub(super) mod early_syntax_class_body;
pub(super) mod early_syntax_expr;
pub(super) mod early_syntax_mod_inst;
pub(super) mod early_syntax_nodes;
pub(super) mod early_syntax_redecl;
pub(super) mod early_syntax_redecl_bind;
pub(super) mod early_syntax_state;
pub(super) mod expressions;
pub(super) mod expressions_key;
pub(super) mod facts;
pub(super) mod facts_nesting;
#[cfg(test)]
mod facts_nesting_test;
pub(super) mod flow;
pub(super) mod flow_cleanup;
pub(super) mod flow_reach;
pub(super) mod flow_reach_jumps;
pub(super) mod flow_reach_map;
pub(super) mod flow_reach_scan;
pub(super) mod imports;
pub(super) mod js_children;
pub(super) mod jsx_children;
pub(super) mod patterns;
pub(super) mod patterns_carrier;
pub(super) mod query_facts;
pub(super) mod scratch;
pub(super) mod semantics;
pub(super) mod semantics_child_index;
pub(super) mod semantics_locate;
pub(super) mod single_child;
pub(super) mod token_mask;
pub(super) mod tokens;
pub(super) mod tokens_scan;
pub(super) mod ts_decl_children;
pub(super) mod ts_type_children;
pub(super) mod walk;
