#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use instrumentation::Instruments;

/// Reusable O(1)-stack linked draft AST arena and iterative preorder flattener.
pub mod draft;
/// Public crate factory constructing the top-level parser contract verification service.
pub mod factory;
/// Standalone flat-preorder parser service and session port contracts.
pub mod parser;
/// Compact flat preorder AST representation, read views, checked builder, and structural validation.
pub mod tree;
/// Reusable parser contract verification harness and measured invariant service.
pub mod verification;
/// Strictly iterative O(1)-call-stack preorder traversal over flat preorder trees.
pub mod walk;
