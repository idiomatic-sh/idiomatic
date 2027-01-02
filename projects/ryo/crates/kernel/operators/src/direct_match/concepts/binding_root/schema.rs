//! Indexed binding-root clause classification and semantic summary filter mappings.

use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK,
    BindingNodeFilter, KindMask, SEMANTIC_SUMMARY_EMPTY, SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
    SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING, SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_UNBOUND_NAME, SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
    SemanticSummaryMask,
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

impl From<&[KindBits]> for RootKindCheck {
    fn from(kinds: &[KindBits]) -> Self {
        match kinds {
            [only] => Self::Single(*only),
            many => {
                let mut mask = EMPTY_KIND_MASK;
                mask.extend(many.iter().copied());
                Self::Mask(mask)
            }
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

/// Deterministic ordering key grouping `BindingRootClause` entries by `BindingNodeFilter`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FilterSortKey(pub(crate) u8);

impl From<BindingNodeFilter> for FilterSortKey {
    #[inline]
    fn from(filter: BindingNodeFilter) -> Self {
        match filter {
            BindingNodeFilter::WriteWithoutRead => Self(0),
            BindingNodeFilter::Shadowed => Self(1),
            BindingNodeFilter::Unbound => Self(2),
            BindingNodeFilter::AlternativeDeclarations => Self(3),
            BindingNodeFilter::ZeroValueRead => Self(4),
            BindingNodeFilter::ZeroRead => Self(5),
            BindingNodeFilter::SingleRead => Self(6),
            BindingNodeFilter::AllBindings => Self(7),
        }
    }
}

/// Wrapper mapping a [`BindingNodeFilter`] to its corresponding file-level [`SemanticSummaryMask`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BindingFilterSummaryMask(pub(crate) SemanticSummaryMask);

impl From<BindingNodeFilter> for BindingFilterSummaryMask {
    #[inline]
    fn from(filter: BindingNodeFilter) -> Self {
        Self(match filter {
            BindingNodeFilter::ZeroRead => SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING,
            BindingNodeFilter::ZeroValueRead => SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
            BindingNodeFilter::SingleRead => SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
            BindingNodeFilter::Unbound => SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
            BindingNodeFilter::AlternativeDeclarations => SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
            BindingNodeFilter::Shadowed => SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
            BindingNodeFilter::WriteWithoutRead => SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
            BindingNodeFilter::AllBindings => SEMANTIC_SUMMARY_EMPTY,
        })
    }
}
