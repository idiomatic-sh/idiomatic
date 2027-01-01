//! Canonical atom stream types and unified worklist state for `ExtractPlan`, `ComparePlan`, and capabilities.

use crate::domain::match_digest::types::{CanonicalAtom, CanonicalText, MatchWorkBuf};
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_plan::compare_plan::types::{
    CompareClause, CompareExpr, ComparePredicate, ExtractClause, ExtractColumnPlan, RelationSchema,
};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::{GrammarClosure, WordText};

mod conversions;

/// Canonical atom stream converted from an [`ExtractPlan`](ryo_plan::compare_plan::types::ExtractPlan).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExtractPlanAtoms<'a>(pub(crate) Vec<CanonicalAtom<'a>>);

/// Canonical atom stream converted from a [`ComparePlan`](ryo_plan::compare_plan::types::ComparePlan).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ComparePlanAtoms<'a>(pub(crate) Vec<CanonicalAtom<'a>>);

/// Canonical atom stream converted from [`ProviderCapabilities`](ryo_relations::description::types::ProviderCapabilities).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CapabilityAtoms(pub(crate) Vec<CanonicalAtom<'static>>);

/// Canonical atom stream converted from one [`GrammarClosure`](ryo_relations::description::types::GrammarClosure).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GrammarAtoms(pub(crate) Vec<CanonicalAtom<'static>>);

/// Borrowed provider vocabulary, grammar, and capability tuple converted into [`ProviderVocabAtoms`].
pub(crate) struct ProviderVocabDigestInput<'a> {
    /// Registered canonical language name.
    pub(crate) language_name: CanonicalText<'a>,
    /// Provider implementation identity string.
    pub(crate) provider_identity: CanonicalText<'a>,
    /// Walk vocabulary metadata.
    pub(crate) vocab: &'a WalkVocabulary,
    /// Provider grammar closure rows.
    pub(crate) grammar: &'a [GrammarClosure],
    /// Provider capabilities bitmask and flags.
    pub(crate) capabilities: &'a ProviderCapabilities,
}

/// Canonical atom stream converted from one provider's identity, vocabulary, grammar, and capabilities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProviderVocabAtoms<'a>(pub(crate) Vec<CanonicalAtom<'a>>);

/// Explicit worklist item for single-pass zero-suballocation `ExtractPlan` and `ComparePlan` traversal.
pub(super) enum CompareWork<'a> {
    /// Emit one pre-built atom.
    Atom(CanonicalAtom<'a>),
    /// Schedule one [`ExtractClause`].
    ExtractClause(&'a ExtractClause),
    /// Emit one [`ExtractColumnPlan`].
    ExtractColumn(&'a ExtractColumnPlan),
    /// Emit one [`RelationSchema`].
    Schema(&'a RelationSchema),
    /// Schedule one [`CompareClause`].
    CompareClause(&'a CompareClause),
    /// Step one [`ComparePredicate`].
    Pred(&'a ComparePredicate),
    /// Emit trailing comparison operator and right-hand expression for `Count`.
    CountTail {
        /// Numeric comparison operator.
        comparison: Comparison,
        /// Right-hand numeric expression.
        rhs: &'a CompareExpr,
    },
    /// Step one [`CompareExpr`].
    Expr(&'a CompareExpr),
    /// Emit one length-prefixed [`WordText`] tuple row.
    WordRow(&'a [WordText]),
}

/// Reusable single-allocation buffer and dual-tier stack for `ExtractPlan` and `ComparePlan`.
pub(super) struct CompareWorkBuf<'a> {
    /// Shared Stage-1 match buffer and output atom vector.
    pub(super) match_buf: MatchWorkBuf<'a>,
    /// Stage-2 extraction and comparison traversal stack.
    pub(super) cmp_stack: Vec<CompareWork<'a>>,
}
