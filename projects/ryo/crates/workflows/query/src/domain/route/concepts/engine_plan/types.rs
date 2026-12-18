//! Plain pure-domain types for prepared languages, rule packs, routed shards, and slot plans.
use crate::domain::route::types::{ByteLength, FileIndex, Shard, ShardBudget};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::types::ClosedRule;
use ryo_engine::scan::types::{
    BindingPlace, EnabledRule, FileLanguage, RequestPlace, ScanBinding, SelectionNumber,
};
use ryo_engine::screen::types::RelationOffer;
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

/// Owned parser configuration identity string retained on [`PreparedLanguage`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnedLanguageConfig(pub Box<str>);

/// Prepared language metadata derived once from linked connections for a batch.
pub struct PreparedLanguage {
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
pub struct OwnedRulePack {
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
pub struct OwnedRuleGroup<'a> {
    /// Distinct module-catalog packs inside this group.
    pub packs: Vec<OwnedRulePack>,
    /// Validated host relation declarations shared by the group.
    pub hosted: &'a [HostedRelation],
}

/// Selected file indices for one rule after evaluating request and rule globs.
#[derive(Debug)]
pub struct SelectedRuleFiles {
    /// File indices visible to the rule.
    pub files: BTreeSet<FileIndex>,
}

/// Interned per-file enabled-rule selections paired with packed worker shards.
pub struct RoutedShards {
    /// Deduplicated unique enabled-rule lists indexed by [`SelectionNumber`].
    pub selections: Vec<Vec<EnabledRule>>,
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
pub struct RoutingPolicy<'a> {
    /// Target shard count budget.
    pub shard_budget: ShardBudget,
    /// Per-rule row keeping policy.
    pub rows: RowKeeping,
    /// Per-rule [`RequestPlace`] assignments for cross-file requests.
    pub rule_requests: &'a [RequestPlace],
}

/// Prepared per-slot engine bindings and cross-file schedule.
pub struct SlotExecutionPlan {
    /// Scan bindings in ordinal order.
    pub scan_bindings: Vec<ScanBinding>,
    /// All binding places in ordinal order.
    pub all_places: Vec<BindingPlace>,
    /// Rules requiring cross-file evaluation.
    pub closed_rules: Vec<ClosedRule>,
    /// Rule ordinals in slot order.
    pub rule_ordinals: Vec<RuleOrdinal>,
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
pub struct RouteFileLength(pub ByteLength);

/// Whether cross-file project notes require opening readers for present languages with zero enabled rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotesRequirement {
    /// No cross-file rules require project notes; omit languages with zero enabled rules.
    Unwanted,
    /// Cross-file rules require project notes; retain present languages even with zero enabled rules.
    Wanted,
}

/// Owned per-language scan target carrying only the sorted, deduplicated [`BindingPlace`]s
/// actually enabled on at least one file of `language`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedScanTarget {
    /// Target language or unclaimed marker.
    pub language: FileLanguage,
    /// Sorted, deduplicated bindings enabled on at least one file of `language`.
    pub bindings: Vec<BindingPlace>,
}
