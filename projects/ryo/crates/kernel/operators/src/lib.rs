#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Stage-2 multi-file / hosted-relation comparison engine and Stage-1 summary extraction.
pub mod compare;
/// Zero-copy preorder file-walk operators, fused `DispatchTrie`, and flat bytecode VM.
pub mod direct_match;
/// Production-only preorder syntax-tree traversal over `SyntaxTreeProviderServicePort`.
pub mod direct_walk;
/// Root boundary construction delegating to `direct_match::factory::new`.
pub mod factory;
/// Profiled iterative O(N) flat-tree and monotonic auxiliary-span invariant validator service.
pub mod flat_tree_validator;
/// Arena-backed lexical scope and binding table service.
pub mod lexical_scope;
/// Single-file screening and preorder matching runner composing `direct_match` concepts.
pub mod walk_runner;
