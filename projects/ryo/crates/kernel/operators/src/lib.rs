#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Zero-copy preorder file-walk operators, fused `DispatchTrie`, and flat bytecode VM.
pub mod direct_match;
/// Production-only preorder syntax-tree traversal over `SyntaxTreeProviderServicePort`.
pub mod direct_walk;
/// Root boundary construction delegating to `direct_match::factory::new`.
pub mod factory;
/// Single-file screening and preorder matching runner composing `direct_match` concepts.
pub mod walk_runner;
