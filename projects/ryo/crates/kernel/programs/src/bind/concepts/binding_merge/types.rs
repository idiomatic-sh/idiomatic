//! Merge slots, step-phase classification tags, and merged preparation results.
use crate::bind::concepts::classification::types::PreparedAttempt;
use crate::bind::types::{BindEntry, FilledRead, TreeNeed};
use crate::load::errors::RuleRefusal;
use crate::load::types::LoadedRuleBinding;
use crate::load::types::SharedLoadedPlan;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::partition::types::RuleCut;
use ryo_table::table::types::Count;
use std::collections::HashMap;
use std::sync::Arc;

/// Whether a catalog relation is supplied directly by the filesystem engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EngineSupply {
    /// Supplied directly by the filesystem engine regardless of language claim.
    Filesystem,
    /// Supplied according to language declarations and catalog rules.
    LanguageOrCatalog,
}

/// Which execution phase a step belongs to under the active cut and slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepPhase {
    /// Runs in the per-file worker phase.
    File,
    /// Runs in the closed cross-file phase.
    Closed,
}

/// Outcome slot in original binding call order prior to merged preparation.
#[derive(Debug)]
pub enum BindingSlot {
    /// Binding refused before merging; retains its exact load or classification refusal.
    Refused {
        /// Original load ordinal.
        rule: RuleOrdinal,
        /// Actual binding number.
        binding: BindingNumber,
        /// Retained refusal.
        refusal: RuleRefusal,
    },
    /// Binding entered the merged logical call at dense ordinal `dense`.
    Attempted {
        /// Dense position in the merged preparation call.
        dense: Count,
        /// Original load ordinal.
        rule: RuleOrdinal,
        /// Actual binding number.
        binding: BindingNumber,
    },
}

/// Output captured from `Lower::logical` + `Prepare::prepare` or shared-plan reuse over surviving bindings.
#[derive(Debug)]
pub struct MergedBuild {
    /// Result of preparing (or reusing) the merged logical graph.
    pub(crate) prepared: Result<Arc<PreparedProgram>, OperatorFault>,
    /// Mapping from `(BindingNumber, StepNumber)` to merged `PlanNodeId`.
    pub(crate) nodes: StepNodes,
    /// How the merged graph maps back to admitted rules.
    pub(crate) reuse: GraphReuse,
}

/// Dense ordinal mapping and retained owner of a reused prepared graph.
#[derive(Debug)]
pub(crate) enum GraphReuse {
    /// Newly merged graph in request order.
    Fresh,
    /// Load graph in load-time order.
    Loaded(Vec<RuleOrdinal>),
    /// Shared file-slice graph retained while the published bindings live.
    Slice(Vec<RuleOrdinal>, Arc<SharedLoadedPlan>),
}

/// Published reads may all belong to the gate, or have a tail-only partition.
#[derive(Debug)]
pub enum PublishedReads {
    /// The gate reads every input.
    GateOnly,
    /// Gate and tail require different inputs.
    Split(PublishedTailSplit),
}

/// Deterministic 128-bit content hasher (two independent 64-bit mixing lanes) avoiding pointer
/// identity when keying shared `FileSlice` prepared graphs.
pub(crate) struct FingerprintHasher(pub [u64; 2]);

/// Whether a worker binding's `given` aliases override any base relation read by the rule.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GivenOverlap {
    /// None of the binding's `given` relations appear as a base step of the rule.
    Disjoint,
    /// At least one `given` relation overrides a base step, or the rule metadata is missing.
    Overlaps,
}

/// Whether a set of bindings is eligible to reuse a load-wide `FileSlice` [`SharedLoadedPlan`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlicePlanEligibility {
    /// Every binding is distinct, slice-compatible, present in `shared`, and free of live `given` overrides.
    Eligible,
    /// Fallback per-group lowering is required.
    Ineligible,
}

/// Canonical worker rules and rule-binding map for building a load-wide `FileSlice` plan.
pub(crate) struct SliceWorkers {
    /// Worker rules covering every load-admitted rule with `FileSlice` where sliceable.
    pub workers: Vec<WorkerRule>,
    /// Mapping from original rule ordinal to its canonical slice binding and dense ordinal.
    pub rule_bindings: HashMap<RuleOrdinal, LoadedRuleBinding>,
}

/// Result of querying `BindService::slice_cache`.
pub(crate) enum SliceCacheHit {
    /// Active shared load-wide `FileSlice` plan.
    Shared(Arc<SharedLoadedPlan>),
    /// Previously observed ineligible/failing canonical slice build.
    Failed,
    /// No active cache entry for this fingerprint.
    Miss,
}

/// Owned gate-vs-tail split emitted only when a binding actually defers tail reads.
#[derive(Debug)]
pub struct PublishedTailSplit {
    /// Filled catalog relations on gate-required paths.
    pub gate_filled: Box<[FilledRead]>,
    /// Filled catalog relations read only on deferred tail paths.
    pub tail_filled: Box<[FilledRead]>,
    /// Tree needs on gate-required paths.
    pub gate_tree: Box<[TreeNeed]>,
    /// Tree needs read only on deferred tail paths.
    pub tail_tree: Box<[TreeNeed]>,
}

/// One published binding entry paired with its optional sparse gate-vs-tail split.
#[derive(Debug)]
pub struct PublishedEntry {
    /// Public bind entry (accepted `BoundRule` or retained refusal).
    pub entry: BindEntry,
    /// Present only when this binding has at least one deferred tail-only filled relation or tree need.
    pub tail_split: PublishedReads,
}

/// Ordered binding slots prior to merged preparation.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct BindingSlots(pub Vec<BindingSlot>);

impl core::ops::Deref for BindingSlots {
    type Target = Vec<BindingSlot>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for BindingSlots {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<BindingSlot>> for BindingSlots {
    fn from(value: Vec<BindingSlot>) -> Self {
        Self(value)
    }
}

impl From<BindingSlots> for Vec<BindingSlot> {
    fn from(value: BindingSlots) -> Self {
        value.0
    }
}

impl AsRef<[BindingSlot]> for BindingSlots {
    fn as_ref(&self) -> &[BindingSlot] {
        &self.0
    }
}

impl IntoIterator for BindingSlots {
    type Item = BindingSlot;
    type IntoIter = std::vec::IntoIter<BindingSlot>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a BindingSlots {
    type Item = &'a BindingSlot;
    type IntoIter = std::slice::Iter<'a, BindingSlot>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut BindingSlots {
    type Item = &'a mut BindingSlot;
    type IntoIter = std::slice::IterMut<'a, BindingSlot>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<BindingSlot> for BindingSlots {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = BindingSlot>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<BindingSlot> for BindingSlots {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = BindingSlot>,
    {
        self.0.extend(iter);
    }
}

/// Surviving binding attempts submitted for merged preparation.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct PreparedAttempts(pub Vec<PreparedAttempt>);

impl core::ops::Deref for PreparedAttempts {
    type Target = Vec<PreparedAttempt>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PreparedAttempts {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<PreparedAttempt>> for PreparedAttempts {
    fn from(value: Vec<PreparedAttempt>) -> Self {
        Self(value)
    }
}

impl From<PreparedAttempts> for Vec<PreparedAttempt> {
    fn from(value: PreparedAttempts) -> Self {
        value.0
    }
}

impl AsRef<[PreparedAttempt]> for PreparedAttempts {
    fn as_ref(&self) -> &[PreparedAttempt] {
        &self.0
    }
}

impl IntoIterator for PreparedAttempts {
    type Item = PreparedAttempt;
    type IntoIter = std::vec::IntoIter<PreparedAttempt>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PreparedAttempts {
    type Item = &'a PreparedAttempt;
    type IntoIter = std::slice::Iter<'a, PreparedAttempt>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut PreparedAttempts {
    type Item = &'a mut PreparedAttempt;
    type IntoIter = std::slice::IterMut<'a, PreparedAttempt>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<PreparedAttempt> for PreparedAttempts {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PreparedAttempt>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<PreparedAttempt> for PreparedAttempts {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = PreparedAttempt>,
    {
        self.0.extend(iter);
    }
}

/// Published binding entries reconciled in original request order.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct PublishedEntries(pub Vec<PublishedEntry>);

impl core::ops::Deref for PublishedEntries {
    type Target = Vec<PublishedEntry>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PublishedEntries {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<PublishedEntry>> for PublishedEntries {
    fn from(value: Vec<PublishedEntry>) -> Self {
        Self(value)
    }
}

impl From<PublishedEntries> for Vec<PublishedEntry> {
    fn from(value: PublishedEntries) -> Self {
        value.0
    }
}

impl AsRef<[PublishedEntry]> for PublishedEntries {
    fn as_ref(&self) -> &[PublishedEntry] {
        &self.0
    }
}

impl<T, const N: usize> PartialEq<[T; N]> for PublishedEntries
where
    PublishedEntry: PartialEq<T>,
{
    fn eq(&self, other: &[T; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for PublishedEntries {
    type Item = PublishedEntry;
    type IntoIter = std::vec::IntoIter<PublishedEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PublishedEntries {
    type Item = &'a PublishedEntry;
    type IntoIter = std::slice::Iter<'a, PublishedEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut PublishedEntries {
    type Item = &'a mut PublishedEntry;
    type IntoIter = std::slice::IterMut<'a, PublishedEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<PublishedEntry> for PublishedEntries {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PublishedEntry>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<PublishedEntry> for PublishedEntries {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = PublishedEntry>,
    {
        self.0.extend(iter);
    }
}

/// Cut after selecting the complete or file-only slice.
pub(crate) struct EffectiveCut(pub RuleCut);

/// Read the preparation answer without exposing the cache owner.
impl AsRef<Result<Arc<PreparedProgram>, OperatorFault>> for MergedBuild {
    fn as_ref(&self) -> &Result<Arc<PreparedProgram>, OperatorFault> {
        &self.prepared
    }
}
/// Resolve each accepted binding's steps to graph nodes.
impl AsRef<StepNodes> for MergedBuild {
    fn as_ref(&self) -> &StepNodes {
        &self.nodes
    }
}
