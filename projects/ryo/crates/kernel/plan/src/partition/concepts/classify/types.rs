//! Data types for per-operator step locality classification.

use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::Locality;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use std::collections::BTreeSet;

/// Whether a step mixes file-local inputs with source-independent literal relations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiteralMix {
    /// Combines file-local inputs with constant literal inputs.
    LocalWithLiterals,
    /// Does not qualify as a local-plus-literals combination.
    Other,
}

/// Candidate local `subtree-class` step allowed to classify as file-local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalClassCandidate {
    /// No `subtree-class` step is eligible for local promotion.
    Absent,
    /// The single `subtree-class` step at this ordinal may classify as local.
    At(StepNumber),
}

/// Shared classification state for `classify_step`.
#[derive(Debug)]
pub(super) struct ClassifyContext<'a> {
    /// Expanded step table.
    pub steps: &'a Steps,
    /// Anchoring mode.
    pub mode: AnchorMode,
    /// Project relations held inside a per-file slice.
    pub sliced_held: &'a [Relation],
    /// Excluded file-hosted base steps.
    pub excluded: &'a BTreeSet<StepNumber>,
    /// Optional local subtree-class origin step.
    pub local_class: LocalClassCandidate,
    /// Locality classifications for earlier steps.
    pub local: &'a [Locality],
}
