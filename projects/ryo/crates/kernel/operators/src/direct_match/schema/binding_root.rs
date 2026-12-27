//! Indexed binding-root clause classification and semantic summary filter helpers.

use super::ClauseId;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, KindMask, SemanticSummaryMask,
};
use ryo_language::{Flag, KindBits};

/// Option-free root AST kind check for an indexed binding-root clause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RootKindCheck {
    /// Clause matches one exact AST production kind.
    Single(KindBits),
    /// Clause matches any AST production kind raised in this mask.
    Mask(KindMask),
}

impl RootKindCheck {
    /// Construct a `RootKindCheck` from a non-empty slice of allowed AST kinds.
    pub(crate) fn from_kinds(kinds: &[KindBits]) -> Self {
        match kinds {
            [only] => Self::Single(*only),
            many => {
                let mut mask = KindMask::EMPTY;
                mask.extend(many.iter().copied());
                Self::Mask(mask)
            }
        }
    }

    /// Return `Flag::Raised` iff `kind` satisfies this root-kind check.
    #[inline]
    pub(crate) fn matches(&self, kind: KindBits) -> Flag {
        match self {
            Self::Single(expected) => {
                if *expected == kind {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            Self::Mask(mask) => mask[kind],
        }
    }
}

/// AST-rooted emit clause dispatched directly through `SyntaxTreeServicePort::binding_nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BindingRootClause {
    /// Zero-based flat clause ordinal.
    pub(crate) cid: ClauseId,
    /// Semantic binding-node filter selecting indexed candidate roots.
    pub(crate) filter: BindingNodeFilter,
    /// Required AST kind check on each returned binding node.
    pub(crate) root_kind: RootKindCheck,
    /// Raised when the clause's `first_byte` mask is narrower than all ASCII bytes.
    pub(crate) check_first_byte: Flag,
}

/// Deterministic sort key grouping `BindingRootClause` entries by `BindingNodeFilter`.
#[inline]
pub(crate) const fn filter_sort_key(filter: BindingNodeFilter) -> u8 {
    match filter {
        BindingNodeFilter::WriteWithoutRead => 0,
        BindingNodeFilter::Shadowed => 1,
        BindingNodeFilter::Unbound => 2,
        BindingNodeFilter::AlternativeDeclarations => 3,
        BindingNodeFilter::ZeroValueRead => 4,
        BindingNodeFilter::ZeroRead => 5,
        BindingNodeFilter::SingleRead => 6,
        BindingNodeFilter::AllBindings => 7,
    }
}

/// Map a [`BindingNodeFilter`] to its corresponding file-level [`SemanticSummaryMask`] bit.
#[inline]
pub(crate) const fn filter_summary_bit(filter: BindingNodeFilter) -> SemanticSummaryMask {
    match filter {
        BindingNodeFilter::ZeroRead => SemanticSummaryMask::HAS_ZERO_READ_BINDING,
        BindingNodeFilter::ZeroValueRead => SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING,
        BindingNodeFilter::SingleRead => SemanticSummaryMask::HAS_SINGLE_READ_BINDING,
        BindingNodeFilter::Unbound => SemanticSummaryMask::HAS_UNBOUND_NAME,
        BindingNodeFilter::AlternativeDeclarations => SemanticSummaryMask::HAS_ALT_DECL_BINDING,
        BindingNodeFilter::Shadowed => SemanticSummaryMask::HAS_SHADOWED_BINDING,
        BindingNodeFilter::WriteWithoutRead => SemanticSummaryMask::HAS_WRITE_WITHOUT_READ,
        BindingNodeFilter::AllBindings => SemanticSummaryMask::EMPTY,
    }
}
