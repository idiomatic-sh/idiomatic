//! Request, plan, rule, and measuring-point types owned by lowering.

use super::schema::RuleId;
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::RuleRole;
use crate::expansion::types::Steps;
use crate::lower::concepts::projection_bases::types::LogicalEmitRecord;
use crate::lower::concepts::projection_bases::types::LogicalSubjectRecord;
use crate::lower::concepts::projection_bases::types::MergedNode;
use crate::lower::concepts::projection_bases::types::OwnedDeclaration;
use crate::lower::errors::PlanError;
use crate::partition::types::RuleCut;
use crate::partition::types::RuleSlice;
use rustc_hash::FxHashMap;
use rustc_hash::FxHashSet;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::SharedExpression;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operands::types::SharedItems;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SharedRows;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::types::StepCount;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::parse::types::ParsedModules;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use std::collections::BTreeMap;
use std::collections::HashMap;

/// What one load hands to [`crate::lower::interface::LowerServicePort::lower`].
#[derive(Clone, Copy, Debug)]
pub struct LowerRequest<'a> {
    /// One batch per compatible catalog; each lowers once with its producers and observers.
    pub packs: &'a [PackPrograms],
    /// The caller's hosted relations; the cut reads which hold file cells.
    pub hosted: &'a [HostedRelation],
    /// The shape of every relation a linked language declares.
    pub declared: &'a [DeclaredShape],
    /// The linked languages' syntax kind vocabularies.
    pub kinds: &'a KindVocabularies,
}

/// One pack: the rules lowered together and the parsed fragments they share.
#[derive(Clone, Debug)]
pub struct PackPrograms {
    /// The pack's rules, in ordinal order.
    pub rules: Vec<PackRule>,
    /// The parsed fragments imported by those rules.
    pub fragments: ParsedModules,
}

/// One rule within a [`PackPrograms`].
#[derive(Clone, Debug)]
pub struct PackRule {
    /// The rule's identifier, key of its parameters.
    pub rule: RuleId,
    /// The rule's root source identifier.
    pub source: QuerySourceId,
    /// The checked program produced by RyoQL.
    pub program: RuleProgram,
    /// Whether this rule is reported or only observed by another rule.
    pub role: RuleRole,
    /// Original load position, retained across grouping and parse failures.
    pub ordinal: RuleOrdinal,
    /// Tables, observations, and parameters belonging to this consuming rule.
    pub context: RuleContext,
}

/// Caller-supplied parameters, tables, and observations for one consuming rule.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleContext {
    /// Each rule's parameter values, keyed by rule identifier and parameter name.
    pub parameters: BTreeMap<RuleId, BTreeMap<ParameterName, PlanConstant>>,
    /// Caller-supplied static tables.
    pub tables: Vec<ContextTable>,
    /// Observations consumed by this rule.
    pub observations: Vec<ContextObservation>,
}

/// A caller-supplied load-time table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContextTable {
    /// The relation it fills.
    pub relation: RelationName,
    /// Its column names, in order.
    pub columns: Vec<ColumnName>,
    /// Its entries.
    pub entries: Vec<ContextEntry>,
}

/// One row of a [`ContextTable`], in column order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContextEntry(
    /// The values in column order.
    pub Vec<ContextValue>,
);

/// One text value inside a [`ContextEntry`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContextValue(String);

impl From<String> for ContextValue {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<ContextValue> for String {
    fn from(value: ContextValue) -> Self {
        value.0
    }
}

impl AsRef<str> for ContextValue {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// An observation input declared for a consuming rule.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContextObservation {
    /// The observation's written name.
    pub name: ObservationName,
    /// Its column names, in order.
    pub columns: Vec<ColumnName>,
    /// The producing rules feeding this observation.
    pub producers: Vec<ObservationProducer>,
}

/// One producing rule and output feeding a [`ContextObservation`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObservationProducer {
    /// The producing rule, by original load ordinal.
    pub rule: RuleOrdinal,
    /// The observation output name produced by that rule.
    pub output: ObservationName,
}

/// The shape of a relation declared by a linked language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredShape {
    /// The relation name.
    pub name: RelationName,
    /// Its columns and kinds.
    pub shape: Shape,
}

/// What [`crate::lower::interface::LowerServicePort::lower`] returns for one load.
#[derive(Clone, Debug)]
pub struct Plan {
    /// Each relation input, its source, and its schema: input `n` reads `relations[n]`.
    pub relations: Vec<PlanRelation>,
    /// One plan per successfully planned rule.
    pub rules: Vec<PlannedRule>,
    /// Every rule that could not be planned, with its typed reason.
    pub unplanned: Vec<UnplannedRule>,
    /// Original load ordinal to position in `rules`.
    pub indices: HashMap<RuleOrdinal, Count>,
}

/// One rule bound for a worker merge, with its supplied base aliases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerRule {
    /// The planned rule's original load ordinal.
    pub rule: RuleOrdinal,
    /// Each relation input bound to a call-wide supplied table alias.
    pub given: Vec<GivenBase>,
    /// Identifies this binding in [`StepNodes`].
    pub binding: BindingNumber,
    /// Selects whether the ordinary cut or file slice supplies step scopes.
    pub slice: BindingSlice,
}

/// One supplied base relation and its call-wide alias.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GivenBase {
    /// The rule's relation input.
    pub relation: RelationInput,
    /// The call-wide supplied alias.
    pub alias: BaseAlias,
}

/// Identifies a supplied table or layout part in one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BaseAlias(u32);

impl From<u32> for BaseAlias {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<BaseAlias> for u32 {
    fn from(value: BaseAlias) -> Self {
        value.0
    }
}

/// Identifies one bound instance of a load rule in a worker merge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BindingNumber(
    /// Dense binding index.
    pub Count,
);

/// Which locality contract sets step scopes for a [`WorkerRule`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingSlice {
    /// Use the ordinary cut scopes.
    Ordinary,
    /// Use the active file-slice scopes.
    FileSlice,
}

/// One rule's own lowered plan, cut, and slice decided at load.
#[derive(Clone, Debug)]
pub struct PlannedRule {
    /// Original load ordinal.
    pub rule: RuleOrdinal,
    /// Operator steps, renumbered from zero.
    pub steps: Vec<OperatorCall>,
    /// The rule's emit step, if written.
    pub emit: RuleEmit,
    /// Where the rule runs and what crosses between phases.
    pub cut: RuleCut,
    /// Whether held relations can be sliced per file.
    pub slice: RuleSlice,
    /// Ordinary locality for every step in `steps`.
    pub scopes: Vec<StepScope>,
}

/// A rule that [`crate::lower::interface::LowerServicePort::lower`] could not plan.
#[derive(Clone, Debug)]
pub struct UnplannedRule {
    /// Original load ordinal.
    pub rule: RuleOrdinal,
    /// Typed reason matching build 139's refusal text.
    pub reason: PlanError,
}

/// Result of [`crate::lower::interface::LowerServicePort::judge`] for a valid query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JudgedQuery {
    /// Typed checked step count (with observations) or runnable lowered step count.
    pub steps: StepCount,
    /// Emit step's projected column names in order.
    pub headings: Vec<ColumnName>,
}

/// Map each binding and local step number to its merged logical node.
///
/// Indexing requires a known binding and a step in range. For a potentially
/// missing binding use [`BindingNodes::from`] and inspect the returned slice.
///
/// ```
/// use ryo_operators::steps::types::{PlanNodeId, StepNumber};
/// use ryo_plan::lower::types::{BindingNumber, StepNodes};
/// use std::collections::BTreeMap;
///
/// let first = BindingNumber(0.into());
/// let second = BindingNumber(1.into());
/// let shared = PlanNodeId::from(0);
/// let nodes = StepNodes::from(BTreeMap::from([(first, vec![shared]), (second, vec![shared])]));
/// let start = StepNumber::from(0_usize);
/// assert_eq!(nodes[(first, start)], nodes[(second, start)]);
/// ```
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct StepNodes(BTreeMap<BindingNumber, Vec<PlanNodeId>>);

impl From<BTreeMap<BindingNumber, Vec<PlanNodeId>>> for StepNodes {
    fn from(value: BTreeMap<BindingNumber, Vec<PlanNodeId>>) -> Self {
        Self(value)
    }
}

impl AsRef<BTreeMap<BindingNumber, Vec<PlanNodeId>>> for StepNodes {
    fn as_ref(&self) -> &BTreeMap<BindingNumber, Vec<PlanNodeId>> {
        &self.0
    }
}

/// Lookup result for a binding's merged plan nodes inside [`StepNodes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingNodes<'a> {
    /// The binding is present with its ordered merged plan node identifiers.
    Present(&'a [PlanNodeId]),
    /// The binding has no entry in [`StepNodes`].
    Absent,
}

/// Native keys retained between normalization passes for one pack.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct MergeKeys(pub(crate) Vec<Option<NameText<'static>>>);

/// Intermediate owned logical graph built inside [`crate::lower::interface::LowerServicePort::logical`]'s frame.
#[derive(Debug, Default)]
pub struct PreparedLogical<'p> {
    /// Declared external inputs in first-seen order.
    pub(crate) declarations: Vec<OwnedDeclaration>,
    /// Merged logical nodes in dense order.
    pub(crate) nodes: Vec<MergedNode<'p>>,
    /// Per-binding local-step to merged-node mappings.
    pub(crate) bindings: StepNodes,
    /// Emitted outputs.
    pub(crate) emits: Vec<LogicalEmitRecord>,
    /// Subject restrictions for crossings.
    pub(crate) subjects: Vec<LogicalSubjectRecord>,
}

/// Load-wide interning pools for shared literal rows, expressions, and select items.
#[derive(Default, Debug)]
pub struct SharedPlanData {
    /// Interned constant row tables.
    pub(crate) rows: FxHashSet<SharedRows>,
    /// Interned select predicates.
    pub(crate) conditions: FxHashSet<SharedExpression>,
    /// Interned select projection lists.
    pub(crate) projections: FxHashSet<SharedItems>,
}

/// Per-rule extracted [`Steps`] paired with its remapped [`RuleEmit`].
#[derive(Debug)]
pub struct SplitRuleSteps {
    /// Steps reachable from the rule's emit, densely renumbered from 0.
    pub steps: Steps,
    /// Emit pointing at the renumbered step.
    pub emit: RuleEmit,
}

/// Projected output names paired with the base columns they represent.
#[derive(Debug)]
pub struct ProjectedColumns(pub(crate) FxHashMap<ColumnName, ColumnName>);

impl AsRef<FxHashMap<ColumnName, ColumnName>> for ProjectedColumns {
    fn as_ref(&self) -> &FxHashMap<ColumnName, ColumnName> {
        &self.0
    }
}
/// Collaborator bundle passed to [`crate::factory::new`].
#[derive(Debug)]
pub struct LowerParts<S, X, K, T, P, R> {
    /// Merge operations selected by the caller.
    pub merge: S,
    /// Pack expansion seam.
    pub expand: X,
    /// Syntax kind check seam.
    pub kind_check: K,
    /// Typed query checking seam.
    pub typing: T,
    /// Marking passes seam.
    pub passes: P,
    /// Partition seam.
    pub partition: R,
}

/// Ordered input slices borrowing the nodes in one prepared logical graph.
#[derive(Debug)]
pub struct LogicalInputs<'a> {
    /// Graph whose nodes own these inputs.
    pub(crate) prepared: &'a PreparedLogical<'a>,
    /// One ordered list per node, assembled together with the graph borrow.
    pub(crate) lists: Vec<Vec<PlanInput<'a>>>,
}

/// A fact the planner can infer from the available schema and expressions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaResolution<T> {
    /// The referenced item has a unique meaning in this scope.
    Resolved(T),
    /// No binding is established. Conservative passes must keep the original operation.
    Unresolved,
}
