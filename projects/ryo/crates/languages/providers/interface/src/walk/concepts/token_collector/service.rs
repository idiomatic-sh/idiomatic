//! Measured preorder token collector and mask constructors for `SyntaxTreeServicePort` adapters.

use super::interface::TokenCollectorServicePort;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use crate::walk::concepts::syntax_tree::schema::{
    KindMask, MaskAvailability, SemanticSummaryMask, SyntaxTokenList, TokenKindMasks,
    TokenSelection,
};
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};
use instrumentation::{Instruments, PointName};

impl BitOr for SemanticSummaryMask {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for SemanticSummaryMask {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for SemanticSummaryMask {
    type Output = Self;

    #[inline]
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for SemanticSummaryMask {
    #[inline]
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl KindMask {
    /// Empty kind membership mask with all 1,024 bits cleared.
    pub const EMPTY: Self = Self { words: [0_u64; 16] };
}

impl TokenKindMasks {
    /// Sentinel value for adapters that do not precompute file-level token kind masks.
    pub const UNSUPPORTED: Self = Self {
        availability: MaskAvailability::Unsupported,
        present: KindMask::EMPTY,
        adjacent: KindMask::EMPTY,
    };

    /// Construct populated file-level present and adjacent lexical token kind masks.
    #[must_use = "discarding the constructed token kind masks drops the file-level summary"]
    pub const fn supported(present: KindMask, adjacent: KindMask) -> Self {
        Self {
            availability: MaskAvailability::Supported,
            present,
            adjacent,
        }
    }
}

/// Collect lexical tokens in preorder over any [`SyntaxTreeServicePort`] subtree.
#[macro_export]
macro_rules! collect_tree_tokens {
    ($tree:expr, $node:expr, $selection:expr, $out:expr) => {{
        let tree = $tree;
        let selection = $selection;
        let out = $out;
        let mut stack = ::std::vec![$node];
        let mut children =
            $crate::walk::concepts::syntax_tree::schema::NodeList(::std::vec::Vec::new());
        while let ::core::option::Option::Some(cur) = stack.pop() {
            $crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort::tokens(
                tree, cur, selection, out,
            );
            if $crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort::is_leaf(
                tree, cur,
            ) == $crate::Flag::Lowered
            {
                children.0.clear();
                $crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort::children(
                    tree,
                    cur,
                    &mut children,
                );
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }};
}

/// Measured preorder token collector bound to one native syntax tree reference.
pub(super) struct TokenCollectorService<'a, I: Instruments, T: ?Sized> {
    /// Measurement kit bound at construction.
    instruments: I,
    /// Borrowed native syntax tree.
    tree: &'a T,
}

impl<'a, I: Instruments, T: ?Sized> TokenCollectorService<'a, I, T> {
    /// Bind the measurement kit and native syntax tree reference.
    pub(super) const fn new(instruments: I, tree: &'a T) -> Self {
        Self { instruments, tree }
    }
}

impl<I, T> TokenCollectorServicePort for TokenCollectorService<'_, I, T>
where
    I: Instruments,
    T: SyntaxTreeServicePort + ?Sized,
{
    type Node = T::Node;

    fn collect_span_tokens(
        &self,
        node: Self::Node,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TokenCollectorService.collect_span_tokens)
            )),
            || crate::collect_tree_tokens!(self.tree, node, selection, out),
        );
    }

    fn collect_file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        self.collect_span_tokens(self.tree.root(), selection, out);
    }
}
