//! Internal and edge-composable sub-concepts of `direct_match`.

pub(crate) mod binding_root;
pub mod compiler;
pub(crate) mod compiler_dag_ir;
pub(crate) mod compiler_screening;
pub(crate) mod compiler_shape;
pub(crate) mod compiler_trie;
pub(crate) mod compiler_vm;
pub mod decision_dag;
pub mod evaluator;
pub mod flow_reachability;
pub mod matched_hits;
pub mod matcher;
pub(crate) mod program_ir;
pub(crate) mod screen_ir;
pub mod screener;
pub mod token_roots;
pub(crate) mod vm_fused;
pub mod vm_ir;
pub(crate) mod vm_ops;
pub(crate) mod vm_search;
pub(crate) mod vm_trie;
