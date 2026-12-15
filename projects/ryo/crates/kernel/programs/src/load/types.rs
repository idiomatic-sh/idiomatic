//! Request, answer, admission, coverage, refusal, measuring-point, and `Programs` types.

pub use crate::load::errors::RuleRefusal;
use ryo_operators::{
    HostedNumber, OperatorCall, ParameterName, PlanConstant, PlanNodeId, PreparedProgram,
    RelationInput, RuleOrdinal, StepNumber, StepScope,
};
use ryo_plan::{
    lower::types::{
        BindingNumber, BindingSlice, ContextObservation, ContextTable, DeclaredShape, PlanEmit,
        PlanRelation, RuleEmit, RuleId, RuleRole, StepNodes, UnplannedRule,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_relations::{
    catalog::types::Relation,
    description::types::{HostedRelation, KindVocabulary, RelationName},
};
use ryo_ryoql::{QueryModuleCatalog, RuleText};
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Private alias keeping the signed `(BindingSlice, RuleCoverage)` public layout.
type SliceCoverage = (BindingSlice, RuleCoverage);

/// One group within a lint admission.
#[derive(Clone, Copy, Debug)]
pub struct LoadRequest<'a> {
    /// The group's rules, by module catalog.
    pub packs: &'a [PackSource<'a>],
    /// The referenced host declarations for this compatible group.
    pub hosted: &'a [HostedRelation],
    /// Each linked language's load facts.
    pub languages: &'a [LinkedLanguage],
}

/// The rules of one module catalog.
#[derive(Clone, Copy, Debug)]
pub struct PackSource<'a> {
    /// The catalog, parsed once.
    pub modules: &'a QueryModuleCatalog,
    /// Its rules.
    pub rules: &'a [RuleSource<'a>],
}

/// One rule as the caller wrote it.
#[derive(Clone, Copy, Debug)]
pub struct RuleSource<'a> {
    /// Its identifier.
    pub rule: &'a RuleId,
    /// Reported or only observed.
    pub role: RuleRole,
    /// Its text.
    pub text: &'a RuleText,
    /// Its parameter values.
    pub parameters: &'a [Parameter],
    /// Producer outputs addressed in the original load numbering.
    pub observes: &'a [ContextObservation],
    /// Original load position assigned before grouping or parsing.
    pub ordinal: RuleOrdinal,
    /// The bound tables for this consumer, empty when none are supplied.
    pub tables: &'a [ContextTable],
}

/// One parameter value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// The parameter's name.
    pub name: ParameterName,
    /// Its value.
    pub value: PlanConstant,
}

/// The link composer's load facts for a language, assembled from its linked names and declarations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedLanguage {
    /// Its kinds, read by the kind check.
    pub vocabulary: KindVocabulary,
    /// How it supplies each relation, read at bind.
    pub supplies: Vec<RelationSupply>,
    /// The relations it declares, with their shapes.
    pub declares: Vec<DeclaredShape>,
}

/// How a language supplies one relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RelationSupply {
    /// The relation.
    pub relation: Relation,
    /// How it is supplied.
    pub supply: Supply,
}

/// How a language supplies a relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Supply {
    /// A numbered loan of rows the language already holds.
    Embedded,
    /// Filled by the language per file.
    Filled,
    /// Read over the file's own tree.
    Tree,
    /// Not supplied; an optional relation answers unavailable.
    Unavailable,
}

/// What [`crate::load::interface::LoadServicePort::load`] answers for one call.
#[derive(Debug)]
pub struct LoadedRules {
    /// The accepted rules, lowered and prepared.
    pub programs: Programs,
    /// Each refused rule and why, in original request order.
    pub refused: Vec<RefusedRule>,
}

/// One refused rule.
#[derive(Clone, Debug)]
pub struct RefusedRule {
    /// The rule, by original load ordinal.
    pub rule: RuleOrdinal,
    /// Why the rule was refused.
    pub refusal: RuleRefusal,
}

/// One lowered base occurrence retained for closed execution to select relations and seed inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramBase {
    /// The relation name matched against selected inputs.
    pub name: RelationName,
    /// The pack-wide relation input seeded in the rule's own prepared plan.
    pub input: RelationInput,
    /// The node seeded in the rule's own prepared plan.
    pub node: PlanNodeId,
}

/// Reachability and negative dependencies used to report partial evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleCoverage {
    /// Scope of the rule's output.
    pub emit: StepScope,
    /// Local steps consumed by a closed step.
    pub frontiers: Box<[StepNumber]>,
    /// Relations reached from the output.
    pub reads: Box<[RelationName]>,
    /// Inputs whose absence changes a file result.
    pub negative_file: Box<[RelationName]>,
    /// Inputs whose absence changes a project result.
    pub negative_project: Box<[RelationName]>,
}

/// A rule's admission flags, read by lint to choose closed or per-file work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Admission {
    /// Whether a host relation the rule reads has a `File` column.
    pub file_cells: HostFiles,
    /// Whether a referenced host has a `File` column and every such base occurrence is local.
    pub sliced_host: HostSlicing,
    /// Whether the rule reads the project's file inventory (`filesystem.file`).
    pub file_inventory: InventoryNeed,
    /// Whether the rule's project relations are proved file-sliced.
    pub layout: LayoutUse,
}

/// Whether a host relation the rule reads carries file cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HostFiles {
    /// A referenced host relation has a `File` column.
    Keyed,
    /// No referenced host relation has a `File` column.
    Unkeyed,
}

/// Whether every referenced `File`-bearing host base occurrence is file-local.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HostSlicing {
    /// At least one referenced `File`-bearing host exists and all occurrences are local.
    Sliced,
    /// No referenced `File`-bearing host exists, or at least one occurrence is nonlocal.
    Unsliced,
}

/// Whether the rule reads `filesystem.file`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum InventoryNeed {
    /// The rule reads `filesystem.file`.
    Needed,
    /// The rule does not read `filesystem.file`.
    Unneeded,
}

/// Whether the rule's project relations are proved file-sliced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LayoutUse {
    /// The project relations are proved file-sliced and host-checked.
    Proved,
    /// They are not proved file-sliced.
    Unproved,
}

/// Internal storage for an admitted rule sharing a single prepared graph across a load.
#[derive(Debug)]
pub(crate) struct AdmittedRecord {
    /// Shared prepared graph prepared against this load dictionary.
    pub plan: Arc<PreparedProgram>,
    /// Base occurrences keeping their prepared-plan node addresses.
    pub bases: Box<[ProgramBase]>,
    /// Referenced host declaration indices determining which bindings need caller tables.
    pub hosted: Box<[HostedNumber]>,
    /// Flags used by lint to select the execution path.
    pub admission: Admission,
    /// Effective cut with crossing steps mapped to `plan`'s node addresses when loaded via a
    /// shared graph, or `None` when constructed via the public `programs` constructor.
    pub cut: Option<RuleCut>,
}

/// Owned data for a successfully prepared rule.
#[derive(Debug)]
pub struct AdmittedRule {
    /// The own graph prepared against this load dictionary.
    pub plan: PreparedProgram,
    /// Base occurrences keeping their own-plan node addresses.
    pub bases: Box<[ProgramBase]>,
    /// Referenced host declaration indices determining which bindings need caller tables.
    pub hosted: Box<[HostedNumber]>,
    /// Flags used by lint to select the execution path.
    pub admission: Admission,
    /// Coverage for the ordinary cut and each eligible file slice.
    pub coverage: Vec<SliceCoverage>,
}

/// Outcome of one rule in original request order.
#[derive(Debug)]
pub struct LoadEntry {
    /// Original request ordinal used by all rule reads.
    pub rule: RuleOrdinal,
    /// Own-plan reads or the reason the rule cannot run.
    pub result: Result<AdmittedRule, RuleRefusal>,
}

/// Shared immutable load plans, refusals, host declarations, admission, coverage, and seed words.
///
/// Only [`crate::load::service::programs`] or [`crate::load::interface::LoadServicePort::load`] can construct `Programs`.
///
/// ```compile_fail,E0423
/// use ryo_programs::Programs;
/// fn forged() -> Programs {
///     Programs(todo!())
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Programs(SharedPrograms);

/// Private shared handle backing [`Programs`].
#[derive(Clone, Debug)]
pub(crate) struct SharedPrograms(pub Arc<ProgramsState>);

/// Load-time merged binding and dense rule ordinal for one original rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoadedRuleBinding {
    /// Load-time dense binding number in the shared prepared graph.
    pub binding: BindingNumber,
    /// Load-time dense rule ordinal in the shared prepared graph.
    pub dense: RuleOrdinal,
}

/// Reusable load-time merged prepared graph and rule-to-binding map for zero-copy `Bind::bind` reuse.
#[derive(Debug)]
pub(crate) struct SharedLoadedPlan {
    /// Merged prepared operator graph built once during `LoadServicePort::load`.
    pub plan: Arc<PreparedProgram>,
    /// Step-to-node mapping indexed by load-time dense `BindingNumber`.
    pub nodes: StepNodes,
    /// Mapping from original `RuleOrdinal` to its load-time binding and dense ordinal.
    pub rule_bindings: HashMap<RuleOrdinal, LoadedRuleBinding>,
}

/// Compact index into [`CompactCatalog::step_pool`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PoolStepIndex(pub u32);

/// Compact planned rule storing indices into [`CompactCatalog::step_pool`] instead of cloning
/// every shared [`OperatorCall`] across rules.
#[derive(Debug)]
pub(crate) struct CompactPlannedRule {
    /// Original load rule ordinal.
    pub rule: RuleOrdinal,
    /// Indices into [`CompactCatalog::step_pool`] in local step order.
    pub step_indices: Box<[PoolStepIndex]>,
    /// Rule emit descriptor.
    pub emit: RuleEmit,
    /// Rule cut descriptor.
    pub cut: RuleCut,
    /// Optional per-file slice descriptor.
    pub slice: RuleSlice,
    /// Ordinary per-step execution scopes.
    pub scopes: Vec<StepScope>,
}

/// Deduplicated lowered catalog plan stored inside [`ProgramsState`].
#[derive(Debug)]
pub(crate) struct CompactCatalog {
    /// Relation declarations indexed by `RelationInput`.
    pub relations: Vec<PlanRelation>,
    /// Deduplicated operator call pool shared across all rules in this catalog.
    pub step_pool: Vec<OperatorCall>,
    /// Compact planned rules indexing into `step_pool`.
    pub rules: Vec<CompactPlannedRule>,
    /// Rules that failed lowering.
    pub unplanned: Vec<UnplannedRule>,
    /// Mapping from original rule ordinal to index in `rules`.
    pub indices: HashMap<RuleOrdinal, Count>,
}

/// Private backing storage shared across clones of [`Programs`].
#[derive(Debug)]
pub(crate) struct ProgramsState {
    /// Frozen load dictionary retaining the seed and single-rule words.
    pub symbols: FrozenDictionary,
    /// Reserved empty-spelling NULL identity preserved in every worker seed.
    pub absent: TextId,
    /// Owned compacted catalog plans with deduplicated operator call pools.
    pub catalogs: Vec<CompactCatalog>,
    /// Refusals retained by original load ordinal.
    pub refusals: BTreeMap<RuleOrdinal, RuleRefusal>,
    /// Original load ordinal to admitted rule position in `admitted`.
    pub admitted_index: BTreeMap<RuleOrdinal, Count>,
    /// Owned admitted rule payloads, indexed by `admitted_index`.
    pub admitted: Vec<AdmittedRecord>,
    /// Original load ordinal to written emit position in `emits`.
    pub emit_index: BTreeMap<RuleOrdinal, Count>,
    /// Written emit descriptors, indexed by `emit_index`.
    pub emits: Vec<PlanEmit>,
    /// Original load ordinal to ordinary coverage position in `coverages`.
    pub ordinary_coverage: BTreeMap<RuleOrdinal, Count>,
    /// Original load ordinal to file-slice coverage position in `coverages`.
    pub slice_coverage: BTreeMap<RuleOrdinal, Count>,
    /// Coverage descriptors, indexed by `ordinary_coverage` and `slice_coverage`.
    pub coverages: Vec<RuleCoverage>,
    /// Original load ordinal to its catalog and planned-rule positions.
    pub plan_index: BTreeMap<RuleOrdinal, PlanLocation>,
    /// Shared load-time prepared program reusable by `BindService::bind` without duplicating the DAG.
    pub shared_build: Option<SharedLoadedPlan>,
}

/// Position of a planned rule within [`ProgramsState::catalogs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlanLocation {
    /// Index into [`ProgramsState::catalogs`].
    pub catalog: Count,
    /// Index into that catalog's `rules`.
    pub planned: Count,
}

impl From<SharedPrograms> for Programs {
    fn from(value: SharedPrograms) -> Self {
        Self(value)
    }
}

impl AsRef<ProgramsState> for Programs {
    fn as_ref(&self) -> &ProgramsState {
        &self.0.0
    }
}

/// The crate's measuring points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProgramsPoint {
    /// `programs.load`: one call.
    Load,
    /// `programs.load.parse`: around the injected parser.
    LoadParse,
    /// `programs.load.lower`: around the injected lowering.
    LoadLower,
    /// `programs.load.assemble`: assembling [`Programs`].
    LoadAssemble,
    /// `programs.bind`: one compatible load and language.
    Bind,
    /// `programs.bind.rule`: one rule bound.
    BindRule,
}

/// Measurement count names recorded by `programs`' services.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ProgramsCount {
    /// `rows_in`.
    RowsIn,
    /// `rows_out`.
    RowsOut,
}

/// Outcome names recorded by `programs`' services.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ProgramsOutcome {
    /// `accepted`.
    Accepted,
    /// `refused`.
    Refused,
}
