//! Pure Starlark-free query-DSL sub-concepts.

pub(crate) mod args;
pub(crate) mod glob_args;
pub(crate) mod globals;
pub(crate) mod globals_policy;
pub(crate) mod ir_call;
pub(crate) mod ir_expr;
pub(crate) mod ir_handle;
pub(crate) mod ir_ids;
pub(crate) mod ir_ops;
pub(crate) mod materialize;
pub(crate) mod ops_cross;
pub(crate) mod ops_nav;
pub(crate) mod ops_select;
pub(crate) mod ops_selector;
pub(crate) mod path_args;
pub(crate) mod pred_apply;
pub(crate) mod pred_args;
pub(crate) mod value_dispatch;
pub(crate) mod value_tables;
pub(crate) mod value_text;
pub(crate) mod vocab;
