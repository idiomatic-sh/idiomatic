#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Pure flat-tree and auxiliary-span invariant validation port.
pub mod flat_tree_validator;
/// Standalone flat-preorder parser service and session port contracts.
pub mod parser;
/// Compact flat preorder AST node schema, types, and invariant errors.
pub mod tree;
/// Shared parser contract sample types, depth/stack schemas, and error definitions.
pub mod verification;
/// Strictly iterative preorder visitor contract, control types, and walk errors.
pub mod walk;
