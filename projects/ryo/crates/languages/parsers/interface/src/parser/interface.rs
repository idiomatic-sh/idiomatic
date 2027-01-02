//! Stateless `&self` flat preorder parser contract for standalone Ryo parser crates.

use super::types::SessionContext;
use crate::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use crate::tree::errors::ParseError;
use crate::tree::types::{BufferCapacity, ParsedTree, ParserSource};
use core::fmt::Debug;

/// Bound parse session pairing an immutable parser with caller-owned reusable storage.
pub trait ParserSessionServicePort<K, F, E> {
    /// Parse `source` iteratively into the bound storage and lend a validated flat preorder tree.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates the grammar, overflows 32-bit offsets/indices,
    /// or fails post-parse tree invariant checks.
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, K, F, E>, ParseError>;

    /// Total retained element capacity across primary reusable AST/parser buffers.
    fn retained_capacity(&self) -> BufferCapacity;

    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    fn reset_storage(&mut self);
}

/// Stateless flat preorder parser contract implemented by standalone `idiomatic-sh-ryo-parser-*` crates.
///
/// Implementations hold no per-file mutable state (`&self` only); callers allocate one
/// passive [`Self::Storage`] per worker thread, bind a borrowed [`Self::Session`] via `From`,
/// invoke [`ParserSessionServicePort::parse`] on each file, and call
/// [`ParserSessionServicePort::reset_storage`] between files to enforce bounded retention.
pub trait ParserServicePort: Sized {
    /// Compact language-specific AST node kind.
    type Kind: Copy + Eq + Debug;
    /// Compact language-specific structural field role.
    type Field: Copy + Eq + Debug;
    /// Passive reusable worker-local parser and flat-node scratch storage.
    type Storage;
    /// Optional borrowed language-specific metadata returned alongside the flat tree.
    type Extra;
    /// Borrowed parse session binding `&self`, reusable `&mut Self::Storage`, and `&V`.
    type Session<'a, V: FlatTreeValidatorServicePort + 'a>: ParserSessionServicePort<
            Self::Kind,
            Self::Field,
            Self::Extra,
        > + From<(&'a Self, SessionContext<'a, Self::Storage, V>)>
    where
        Self: 'a;

    /// Allocate fresh empty worker-local scratch storage for this parser.
    fn storage(&self) -> Self::Storage;
}
