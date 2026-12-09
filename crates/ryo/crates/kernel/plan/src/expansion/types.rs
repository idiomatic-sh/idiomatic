//! Expanded operator steps and internal expansion state shared with passes, partition, and lower.

use crate::lower::types::{PlanLoweringError, PlanRelation, RuleEmit, RuleRole};
use crate::partition::types::BaseUse;
use ryo_operators::{OperatorCall, OperatorFault, RuleOrdinal, StepNumber};
use ryo_ryoql::{Attribution, QuerySpan};
use ryo_table::Shape;
use std::collections::HashMap;

/// Crate-internal storage behind [`Steps`].
#[derive(Clone, Debug)]
pub(crate) struct StepsInner {
    /// Typed operator calls in step order.
    pub calls: Vec<OperatorCall>,
    /// Direct consumer steps for each step.
    pub readers: Vec<Vec<StepNumber>>,
    /// Direct input steps for each step.
    pub inputs: Vec<Vec<StepNumber>>,
    /// Admitted output shapes for each step.
    pub shapes: Vec<Shape>,
    /// Whether each step is emitted by an emitting rule.
    pub emitted: Vec<ryo_tree::Presence>,
    /// Per-rule emit records indexed by rule ordinal.
    pub emits: HashMap<RuleOrdinal, RuleEmit>,
    /// Direct base uses per step in operand order.
    pub bases: Vec<Vec<BaseUse>>,
    /// Fallback empty emit returned when a rule has no recorded emit.
    pub unwritten: RuleEmit,
    /// Fallback empty shape returned for an out-of-range step.
    pub empty_shape: Shape,
    /// File-inventory relation resolved through the injected `Catalog`, if declared.
    pub file_inventory: Option<ryo_relations::Relation>,
}

/// One pack's expanded steps and the facts read by passes and partition.
#[derive(Clone, Debug)]
pub struct Steps(StepsInner);

impl From<StepsInner> for Steps {
    fn from(value: StepsInner) -> Self {
        Self(value)
    }
}

impl From<Steps> for StepsInner {
    fn from(value: Steps) -> Self {
        value.0
    }
}

impl AsRef<StepsInner> for Steps {
    fn as_ref(&self) -> &StepsInner {
        &self.0
    }
}

impl AsMut<StepsInner> for Steps {
    fn as_mut(&mut self) -> &mut StepsInner {
        &mut self.0
    }
}

/// A rule that expanded cleanly within a pack.
#[derive(Clone, Debug)]
pub(crate) struct ExpandedRule {
    /// Original rule ordinal.
    pub ordinal: RuleOrdinal,
    /// Emitting or observed role.
    pub role: RuleRole,
    /// Resolved rule emit.
    pub emit: RuleEmit,
}

/// Why one rule failed during pack expansion.
#[derive(Clone, Debug)]
pub(crate) enum ExpandedFailure {
    /// Lowering refusal (`NotGiven`, `OperatorArgument`, `UnknownStep`, etc.).
    Lowering(PlanLoweringError),
    /// Operator schema admission failed on a lowered step.
    Admission {
        /// Step whose schema failed admission.
        step: StepNumber,
        /// Attribution of the failing step.
        origin: Attribution,
        /// Span of the failing step.
        span: QuerySpan,
        /// Operator fault reported by `OperatorCatalog::shape`.
        fault: OperatorFault,
    },
}

/// A rule that failed to expand within a pack.
#[derive(Clone, Debug)]
pub(crate) struct ExpandedUnplanned {
    /// Original rule ordinal.
    pub ordinal: RuleOrdinal,
    /// Emitting or observed role.
    pub role: RuleRole,
    /// Failure reason.
    pub failure: ExpandedFailure,
}

/// Complete output of expanding one compatible pack.
#[derive(Clone, Debug)]
pub(crate) struct ExpandedPack {
    /// Expanded, hash-consed steps and admitted shapes.
    pub steps: Steps,
    /// Admitted relation declarations indexed by `RelationInput`.
    pub relations: Vec<PlanRelation>,
    /// Rules that expanded cleanly.
    pub rules: Vec<ExpandedRule>,
    /// Rules that failed expansion, in recording order.
    pub unplanned: Vec<ExpandedUnplanned>,
}

/// Hash-consed step interning index shared by expansion, splitting, and logical merging.
#[derive(Debug, Default)]
pub(crate) struct SharedSteps {
    /// Interned operator calls in dense step order.
    pub steps: Vec<OperatorCall>,
    /// Hash table mapping call hash to dense step ordinal.
    pub numbers: hashbrown::HashTable<InternedStep>,
    /// Hasher used for call fingerprinting.
    pub hasher: hashbrown::DefaultHashBuilder,
}

/// Fingerprint of an interned [`OperatorCall`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StepHash(pub u64);

/// One bucket entry in [`SharedSteps`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct InternedStep {
    /// Hash of the interned [`OperatorCall`].
    pub hash: StepHash,
    /// Dense ordinal of the interned step.
    pub step: StepNumber,
}

/// Borrowed catalog and operator-catalog pair implementing [`crate::expansion::interface::ExpansionContext`].
pub(crate) struct ExpansionAccess<'a, C, O> {
    /// Built-in relation catalog.
    pub catalog: &'a C,
    /// Operator catalog.
    pub operators: &'a O,
}
