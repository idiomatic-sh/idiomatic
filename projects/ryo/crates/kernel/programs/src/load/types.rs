//! Request, answer, admission, coverage, refusal, measuring-point, and `Programs` types.

use crate::load::errors::RuleRefusal;
use instrumentation::MeasurementCount;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::expansion::types::PlanRelation;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::ContextObservation;
use ryo_plan::lower::types::ContextTable;
use ryo_plan::lower::types::DeclaredShape;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::lower::types::UnplannedRule;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;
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
    /// Source of this graph when rebuilding a plan pool.
    pub origin: PlanOrigin,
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
/// Seed worker dictionaries from the immutable load dictionary.
///
/// ```
/// use ryo_programs::load::types::{Programs, ProgramParts, ProgramSymbolsView, ProgramAbsentWordView};
/// use ryo_symbols::intern::interface::InternServicePort as _;
/// use ryo_symbols::lookup::types::FrozenDictionary;
///
/// let history = ryo_symbols::history::factory::new(instrumentation::Off);
/// let lookup = ryo_symbols::lookup::factory::new(instrumentation::Off, history);
/// let dictionaries = ryo_symbols::factory::new(instrumentation::Off, lookup);
/// let mut words = dictionaries.layer(&FrozenDictionary::default());
/// let empty = b"".as_slice().into();
/// let absent = dictionaries.reserve(&mut words, empty);
/// let loaded = Programs::from(ProgramParts {
///     symbols: dictionaries.freeze(words),
///     absent,
///     catalogs: vec![],
///     rules: vec![],
/// });
///
/// let mut worker = dictionaries.seeded(ProgramSymbolsView::from(&loaded).0);
/// assert_ne!(dictionaries.intern(&mut worker, empty), ProgramAbsentWordView::from(&loaded).0);
/// ```
///
/// Construct from [`ProgramParts`] or use [`crate::load::interface::LoadServicePort::load`].
///
/// ```compile_fail,E0423
/// use ryo_programs::load::types::Programs;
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
pub struct PoolStepIndex(pub u32);

/// Compact planned rule storing indices into [`CompactCatalog::step_pool`] instead of cloning
/// every shared [`OperatorCall`] across rules.
#[derive(Debug)]
pub struct CompactPlannedRule {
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

/// Deduplicated lowered catalog plan retained by [`Programs`].
#[derive(Debug)]
pub struct CompactCatalog {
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
    /// Original validated pool and shared ID, retained only for restored programs.
    pub restored_pool: RestoredPool,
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

/// Borrowed catalog plan and planned rule resolved for an original load ordinal.
pub(crate) struct PlannedEntry<'a> {
    /// Owning compacted catalog plan.
    pub plan: &'a CompactCatalog,
    /// Compact planned rule inside `plan`.
    pub rule: &'a CompactPlannedRule,
}

/// Temporary plan rebuilt for the selected workers.
pub(crate) struct WorkerPlan(pub Plan);
/// Measured input and output quantities in declaration order.
pub(crate) struct RowCounts(pub [MeasurementCount; 2]);

/// Owns the seed, its reserved absent word, lowered catalogs, and ordered rule outcomes.
#[derive(Debug)]
pub struct ProgramParts {
    /// Frozen word seed.
    pub symbols: FrozenDictionary,
    /// Reserved absent identifier.
    pub absent: TextId,
    /// Lowered plans in catalog order.
    pub catalogs: Vec<Plan>,
    /// Original rule order and admission results.
    pub rules: Vec<LoadEntry>,
}

/// Lends the frozen load dictionary that workers seed from.
#[must_use = "Inspect the program symbols returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramSymbolsView<'a>(pub &'a FrozenDictionary);

/// Returns the reserved absent word preserved in every worker seed.
#[must_use = "Inspect the program absent word returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramAbsentWordView(pub TextId);

/// Lends the rule's own prepared graph prepared against the load dictionary.
///
/// Returns the retained refusal or [`RuleRefusal::MissingRecord`] if `rule` was not admitted in `programs`.
#[must_use = "Inspect the program plan returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramPlanView<'a>(pub Result<&'a PreparedProgram, &'a RuleRefusal>);

/// Lends the rule's lowered base occurrences for closed execution to select relations and seed inputs.
///
/// Returns the retained refusal or [`RuleRefusal::MissingRecord`] if `rule` was not admitted in `programs`.
#[must_use = "Inspect the program bases returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramBasesView<'a>(pub Result<&'a [ProgramBase], &'a RuleRefusal>);

/// Lends the rule's referenced host declaration indices.
///
/// Returns the retained refusal or [`RuleRefusal::MissingRecord`] if `rule` was not admitted in `programs`.
#[must_use = "Inspect the program hosted returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramHostedView<'a>(pub Result<&'a [HostedNumber], &'a RuleRefusal>);

/// Lends the rule's load-time admission flags.
///
/// Returns the retained refusal or [`RuleRefusal::MissingRecord`] if `rule` was not admitted in `programs`.
#[must_use = "Inspect the program admission returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramAdmissionView<'a>(pub Result<&'a Admission, &'a RuleRefusal>);

/// Lends the rule's coverage for the selected binding slice.
///
/// Returns the retained refusal or [`RuleRefusal::MissingRecord`] if `rule` has no coverage recorded for `slice`.
#[must_use = "Inspect the program coverage returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramCoverageView<'a>(pub Result<&'a RuleCoverage, &'a RuleRefusal>);

/// Lends the rule's emit descriptor from its lowered plan.
///
/// Returns the retained refusal or [`RuleRefusal::MissingRecord`] if `rule` has no written emit descriptor in `programs`.
#[must_use = "Inspect the program emit returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramEmitView<'a>(pub Result<&'a PlanEmit, &'a RuleRefusal>);

/// Lends the rule's original lowered cut.
///
/// Returns the retained refusal or [`RuleRefusal::MissingRecord`] if `rule` is not present in `programs`.
#[must_use = "Inspect the program cut returned by this lookup."]
#[derive(Clone, Copy, Debug)]
pub struct ProgramCutView<'a>(pub Result<&'a RuleCut, &'a RuleRefusal>);

/// A compacted plan lookup can miss an unplanned or refused rule.
pub(crate) struct PlanLookup<'a>(pub Option<PlannedEntry<'a>>);

/// Identity assigned at graph construction or validated snapshot restoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanOrigin {
    /// Prepared with the shared build.
    Shared,
    /// An independent rule graph.
    Individual,
    /// Original validated pool index of a restored graph.
    Restored(RestoredPlanId),
}

/// Validated index into the restored graph pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RestoredPlanId(pub u32);

/// Retain the pool in its original order, including shared and unreferenced slots.
#[derive(Default, Debug)]
pub(crate) struct RestoredPool {
    /// Prepared graphs indexed by their original snapshot position.
    pub plans: Vec<Arc<PreparedProgram>>,
    /// Shared graph index if supplied by the snapshot.
    pub shared_id: Option<RestoredPlanId>,
}
