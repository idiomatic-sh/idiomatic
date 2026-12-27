//! Modular parsing, AST lowering, tokenization, comments, facts, and SQL scoping passes.

pub(super) mod builder;
pub(super) mod comments;
pub(super) mod dismantle;
pub(super) mod dismantle_dml;
pub(super) mod dismantle_expr;
pub(super) mod dismantle_stmt;
pub(super) mod dismantle_type;
pub(super) mod facts;
pub(super) mod format_type;
pub(super) mod lower;
pub(super) mod lower_driver;
pub(super) mod lower_expr;
pub(super) mod lower_expr_nodes;
pub(super) mod lower_expr_other;
pub(super) mod lower_from;
pub(super) mod lower_from_factors;
pub(super) mod lower_query;
pub(super) mod lower_query_clauses;
pub(super) mod lower_stmt;
pub(super) mod lower_stmt_ddl;
pub(super) mod lower_stmt_leaves;
pub(super) mod parse;
pub(super) mod scope;
pub(super) mod tokens;
