//! Plain pure-domain types for prepared languages, rule packs, routed shards, and slot plans.
use crate::domain::route::types::{ByteLength, FileIndex, Shard, ShardBudget};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use core::slice::Iter as SliceIter;
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::types::ClosedRule;
use ryo_engine::scan::types::{
    BindingPlace, EnabledRule, FileLanguage, RequestPlace, ScanBinding, SelectionNumber,
};
use ryo_engine::screen::types::{RelationOffer, ScreenLanguage};
use ryo_language::connection::types::LanguageBuild;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::ContextObservation;
use ryo_programs::load::types::{LinkedLanguage, Parameter};
use ryo_relations::description::types::{HostedRelation, LanguageName};
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::types::NameText;
use std::collections::BTreeSet;
use std::vec::IntoIter as VecIntoIter;

/// Prepared language metadata collection returned by
/// [`super::interface::LanguagePlanServicePort::prepare_languages`].
#[repr(transparent)]
#[derive(Debug, Default)]
pub(crate) struct PreparedLanguages(pub Vec<PreparedLanguage>);

impl Deref for PreparedLanguages {
    type Target = Vec<PreparedLanguage>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PreparedLanguages {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<PreparedLanguage>> for PreparedLanguages {
    fn from(value: Vec<PreparedLanguage>) -> Self {
        Self(value)
    }
}

impl IntoIterator for PreparedLanguages {
    type Item = PreparedLanguage;
    type IntoIter = VecIntoIter<PreparedLanguage>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PreparedLanguages {
    type Item = &'a PreparedLanguage;
    type IntoIter = SliceIter<'a, PreparedLanguage>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Screen language descriptors returned by
/// [`super::interface::LanguagePlanServicePort::build_screen_languages`].
#[repr(transparent)]
#[derive(Default)]
pub(crate) struct ScreenLanguages<'p>(pub Vec<ScreenLanguage<'p>>);

impl<'p> Deref for ScreenLanguages<'p> {
    type Target = Vec<ScreenLanguage<'p>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ScreenLanguages<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'p> From<Vec<ScreenLanguage<'p>>> for ScreenLanguages<'p> {
    fn from(value: Vec<ScreenLanguage<'p>>) -> Self {
        Self(value)
    }
}

impl<'p> FromIterator<ScreenLanguage<'p>> for ScreenLanguages<'p> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = ScreenLanguage<'p>>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Owned rule packs grouped by module catalog returned by
/// [`super::interface::EnginePlanServicePort::build_rule_packs`].
#[repr(transparent)]
#[derive(Default)]
pub(crate) struct OwnedRulePacks(pub Vec<OwnedRulePack>);

impl Deref for OwnedRulePacks {
    type Target = Vec<OwnedRulePack>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for OwnedRulePacks {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<OwnedRulePack>> for OwnedRulePacks {
    fn from(value: Vec<OwnedRulePack>) -> Self {
        Self(value)
    }
}

/// Rule ordinals eligible for per-file project slicing returned by
/// [`super::interface::EnginePlanServicePort::slice_candidate_ordinals`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SliceCandidateOrdinals(pub Vec<RuleOrdinal>);

impl Deref for SliceCandidateOrdinals {
    type Target = Vec<RuleOrdinal>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SliceCandidateOrdinals {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<RuleOrdinal>> for SliceCandidateOrdinals {
    fn from(value: Vec<RuleOrdinal>) -> Self {
        Self(value)
    }
}

impl PartialEq<Vec<RuleOrdinal>> for SliceCandidateOrdinals {
    fn eq(&self, other: &Vec<RuleOrdinal>) -> bool {
        self.0 == *other
    }
}

/// Deduplicated enabled-rule selection for one equivalence class of files.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct EnabledRuleSelection(pub Vec<EnabledRule>);

impl Deref for EnabledRuleSelection {
    type Target = Vec<EnabledRule>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for EnabledRuleSelection {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<EnabledRule>> for EnabledRuleSelection {
    fn from(value: Vec<EnabledRule>) -> Self {
        Self(value)
    }
}

impl IntoIterator for EnabledRuleSelection {
    type Item = EnabledRule;
    type IntoIter = VecIntoIter<EnabledRule>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a EnabledRuleSelection {
    type Item = &'a EnabledRule;
    type IntoIter = SliceIter<'a, EnabledRule>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Owned per-language scan targets returned by
/// [`super::interface::EnginePlanServicePort::build_scan_targets`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OwnedScanTargets(pub Vec<OwnedScanTarget>);

impl Deref for OwnedScanTargets {
    type Target = Vec<OwnedScanTarget>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for OwnedScanTargets {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<OwnedScanTarget>> for OwnedScanTargets {
    fn from(value: Vec<OwnedScanTarget>) -> Self {
        Self(value)
    }
}

impl FromIterator<OwnedScanTarget> for OwnedScanTargets {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = OwnedScanTarget>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for OwnedScanTargets {
    type Item = OwnedScanTarget;
    type IntoIter = VecIntoIter<OwnedScanTarget>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a OwnedScanTargets {
    type Item = &'a OwnedScanTarget;
    type IntoIter = SliceIter<'a, OwnedScanTarget>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Owned parser configuration identity string retained on [`PreparedLanguage`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OwnedLanguageConfig(pub Box<str>);

/// Prepared language metadata derived once from linked connections for a batch.
pub(crate) struct PreparedLanguage {
    /// Provider name.
    pub name: LanguageName,
    /// Provider build identifier.
    pub build: LanguageBuild,
    /// Parser configuration identity.
    pub config: OwnedLanguageConfig,
    /// Load-time linked language facts.
    pub linked: LinkedLanguage,
    /// Static kind spellings for screening.
    pub kinds: Vec<NameText<'static>>,
    /// Static field spellings for screening.
    pub fields: Vec<NameText<'static>>,
    /// Offered relation descriptors for screening.
    pub offers: Vec<RelationOffer>,
}

impl Debug for PreparedLanguage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(PreparedLanguage))
            .finish_non_exhaustive()
    }
}

/// Owned rule-pack columns grouped by shared module catalog before borrowing into `LoadGroups`.
#[derive(Debug)]
pub(crate) struct OwnedRulePack {
    /// Shared module catalog for all rules in this pack.
    pub modules: QueryModuleCatalog,
    /// Ordered rule identifiers.
    pub ids: Vec<RuleId>,
    /// Ordered rule source texts.
    pub texts: Vec<RuleText>,
    /// Ordered parameter bindings per rule.
    pub params: Vec<Vec<Parameter>>,
    /// Ordered observation bindings per rule.
    pub observes: Vec<Vec<ContextObservation>>,
    /// Ordered rule ordinals.
    pub ordinals: Vec<RuleOrdinal>,
}

/// Owned rule packs paired with their validated host declarations for one load group.
#[derive(Debug)]
pub(crate) struct OwnedRuleGroup<'a> {
    /// Distinct module-catalog packs inside this group.
    pub packs: Vec<OwnedRulePack>,
    /// Validated host relation declarations shared by the group.
    pub hosted: &'a [HostedRelation],
}

/// Selected file indices for one rule after evaluating request and rule globs.
#[derive(Debug)]
pub(crate) struct SelectedRuleFiles {
    /// File indices visible to the rule.
    pub files: BTreeSet<FileIndex>,
}

/// Interned per-file enabled-rule selections paired with packed worker shards.
pub(crate) struct RoutedShards {
    /// Deduplicated unique enabled-rule lists indexed by [`SelectionNumber`].
    pub selections: Vec<EnabledRuleSelection>,
    /// Interned [`SelectionNumber`] for each file ordinal in canonical path order.
    pub selection_per_file: Vec<SelectionNumber>,
    /// Deterministic weighted worker shards.
    pub shards: Vec<Shard>,
}

impl Debug for RoutedShards {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RoutedShards))
            .finish_non_exhaustive()
    }
}

/// Routing policy parameters for
/// [`super::interface::EnginePlanServicePort::build_routed_shards_with_keeping`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RoutingPolicy<'a> {
    /// Target shard count budget.
    pub shard_budget: ShardBudget,
    /// Per-rule row keeping policy.
    pub rows: RowKeeping,
    /// Per-rule [`RequestPlace`] assignments for cross-file requests.
    pub rule_requests: &'a [RequestPlace],
}

/// Prepared per-slot engine bindings and cross-file schedule.
pub(crate) struct SlotExecutionPlan {
    /// Scan bindings in ordinal order.
    pub scan_bindings: Vec<ScanBinding>,
    /// All binding places in ordinal order.
    pub all_places: Vec<BindingPlace>,
    /// Rules requiring cross-file evaluation.
    pub closed_rules: Vec<ClosedRule>,
}

impl Debug for SlotExecutionPlan {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(SlotExecutionPlan))
            .finish_non_exhaustive()
    }
}

/// Per-file byte length fed into
/// [`super::interface::EnginePlanServicePort::build_routed_shards_with_keeping`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RouteFileLength(pub ByteLength);

/// Whether cross-file project notes require opening readers for present languages with zero enabled rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotesRequirement {
    /// No cross-file rules require project notes; omit languages with zero enabled rules.
    Unwanted,
    /// Cross-file rules require project notes; retain present languages even with zero enabled rules.
    Wanted,
}

/// Owned per-language scan target carrying only the sorted, deduplicated [`BindingPlace`]s
/// actually enabled on at least one file of `language`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnedScanTarget {
    /// Target language or unclaimed marker.
    pub language: FileLanguage,
    /// Sorted, deduplicated bindings enabled on at least one file of `language`.
    pub bindings: Vec<BindingPlace>,
}
