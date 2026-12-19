// ignore: idiomatic.arch/file-length - Cohesive exact-certificate derivation, column provenance tracing, and rule clause extraction service.
//! Exact-certificate derivation and catalog-backed column provenance analysis.
use super::constants::{EMPTY_NAME, INLINE_WORD_CLASSIFY_CAP};
use super::interface::{
    BindingRequirementsServicePort, ColumnAnalysisServicePort, ExactRowsServicePort,
    ExactServicePort, ProjectExactServicePort, RelationFactsServicePort, SourceMetadataServicePort,
};
use super::types::ExactColumnsBuf;
use super::types::{
    CollectedClauses, ColumnProvenance, DomainColumnAlignment, ExactColumn, ExactConstant,
    ExactField, ExactFlag, ExactOutputColumn, ExactPolicies, FactKeyColumn, LocationColumn,
    NodeColumnAnchor, Proof, RowDerivation, SourceColumnInfo, TreeDepth,
};
use crate::screen::concepts::clauses::constants::{FIELD_PREFIX, KIND_PREFIX};
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::CertificateFacts;
use crate::screen::concepts::compile::types::FactAvailability;
use crate::screen::concepts::word_patterns::types::PatternText;
use crate::screen::constants::{FLAG_FALSE_BYTES, FLAG_TRUE_BYTES};
use crate::screen::types::{Availability, ScreenLanguage};
use core::fmt::{Debug, Formatter, Result as FmtResult};

use crate::screen::concepts::clauses::types::{
    CachedRequirementLookup, ClauseBinding, ClauseList, ClauseSpelling, DerivedBindingRequirements,
    DerivedRequirements, InsertionState, RawClause, RuleRequirements, UnsatisfiableFlag,
    WordClauseOrigin,
};
use crate::screen::concepts::column_mapping::interface::{
    ClassifyFieldServicePort, ColumnMappingServicePort,
};
use crate::screen::concepts::compile::types::{
    ClauseCollectionInput, DomainId, ExactEligibility, ExactProjectionSpec, ExactRowState,
    FactSlot, NeedId, RootCertificate, RootIndex, TargetOffer, WitnessProgram,
};
use crate::screen::concepts::rule_clauses::interface::{
    RuleClauseDeriveServicePort, RuleClausesServicePort, WordClausesServicePort,
};
use crate::screen::constants::{
    OVERFLOW_RADIX_BITS, OVERFLOW_RADIX_MASK, OVERFLOW_RADIX_SLOTS, REQUIREMENT_LANGUAGE_SLOTS,
    REQUIREMENT_PAGE_RULES, REQUIREMENT_RULE_PAGES,
};
use crate::screen::types::{
    OverflowRuleMap, OverflowTargetMap, RawRuleRequirements, RuleCacheSlot, ScreenCount,
    ScreenPoint, ScreenRequirements, ScreenTarget,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::compare::types::{
    Comparator, ExpressionColumn, Function, PlanConstant, PlanExpression, PlanNumber, SourceAlias,
};
use ryo_operators::operands::types::{RowCondition, SelectedColumns};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::{OperatorCall, OperatorName, SelectArguments};
use ryo_operators::prepare::types::ColumnOrigin;
use ryo_operators::prepare::types::Gate;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RowFailure;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepTest;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::prepare::types::{BoundSource, SelectCall};
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::{Cut, RuleCut};
use ryo_programs::bind::types::{
    BoundCutView, BoundNodeView, BoundPlanView, BoundPrograms, BoundReadsView,
};
use ryo_programs::load::types::ProgramEmitView;
use ryo_programs::load::types::ProgramPlanView;
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::types::{
    Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage, TreeReading,
};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, Count, NameText};
use ryo_tree::tree_read::types::Presence;
use std::array;
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

/// Physical column index of `id` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_ID_COLUMN: u32 = 0_u32;

/// Physical column index of `kind` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_KIND_COLUMN: u32 = 1_u32;

/// Physical column index of `text` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_TEXT_COLUMN: u32 = 2_u32;

/// Physical column index of `span` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_SPAN_COLUMN: u32 = 4_u32;

/// Physical column index of `parent` in `TreeForm::Edges` (`parent, child, ordinal, field, file`).
const EDGE_PARENT_COLUMN: u32 = 0_u32;

/// Physical column index of `child` in `TreeForm::Edges` (`parent, child, ordinal, field, file`).
const EDGE_CHILD_COLUMN: u32 = 1_u32;

/// Physical column index of `field` in `TreeForm::Edges` (`parent, child, ordinal, field, file`).
const EDGE_FIELD_COLUMN: u32 = 3_u32;

/// One `(node, input)` branch hop traversed backwards through `ColumnOrigin::Input`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BranchHop {
    /// Plan node visited at this hop.
    node: PlanNodeId,
    /// Input ordinal selected at `node`.
    input: InputNumber,
}

/// Traced own-tree origin of a column, recording the exact branch path to its leaf.
struct TreeColumnOrigin {
    /// Sequence of branch hops traversed backwards through `ColumnOrigin::Input`.
    path: Vec<BranchHop>,
    /// Tree leaf form (`Elements` or `Edges`).
    form: TreeForm,
    /// Physical column ordinal in the originating tree relation.
    physical: ColumnNumber,
}

/// Shape clause prefix family distinguishing grammar kinds from child fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapePrefix {
    /// Grammar kind term (`k:<kind>`).
    Kind,
    /// Grammar field term (`f:<field>`).
    Field,
}

/// Combines two [`WordClauseOrigin`] values conservatively (`FactColumn` dominates `SourceText`).
const fn combine_word_origin(left: WordClauseOrigin, right: WordClauseOrigin) -> WordClauseOrigin {
    match (left, right) {
        (WordClauseOrigin::SourceText, WordClauseOrigin::SourceText) => {
            WordClauseOrigin::SourceText
        }
        (WordClauseOrigin::FactColumn, _) | (_, WordClauseOrigin::FactColumn) => {
            WordClauseOrigin::FactColumn
        }
    }
}

/// Whether a step preserves exact row identity for certificate propagation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdentityPreservation {
    /// Preserves exact row identity.
    Preserving,
    /// May alter, drop, or combine rows.
    NonPreserving,
}

/// Converts a `Count` column index to [`ColumnNumber`], returning `None` on overflow.
fn col_num_from_index(idx: Count) -> Option<ColumnNumber> {
    match u32::try_from(usize::from(idx)) {
        Ok(val) => Some(ColumnNumber::from(val)),
        Err(_) => None,
    }
}

impl Default for ExactColumnsBuf {
    fn default() -> Self {
        Self {
            inline: array::from_fn(|_| ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Other,
            }),
            inline_len: Count::from(0_usize),
            overflow: Vec::new(),
        }
    }
}
impl ExactColumnsBuf {
    /// Appends one column entry.
    fn push(&mut self, col: ExactColumn) {
        let len = usize::from(self.inline_len);
        if self.overflow.is_empty()
            && let Some(slot) = self.inline.get_mut(len)
        {
            *slot = col;
            self.inline_len = Count::from(len + 1_usize);
            return;
        }
        if self.overflow.is_empty() {
            self.overflow.extend_from_slice(&self.inline);
        }
        self.overflow.push(col);
    }

    /// Finalizes the accumulated columns into a single shared `Arc<[ExactColumn]>`.
    fn into_arc(self) -> Arc<[ExactColumn]> {
        if self.overflow.is_empty() {
            let len = usize::from(self.inline_len);
            let collected: Vec<ExactColumn> = self.inline.into_iter().take(len).collect();
            Arc::from(collected)
        } else {
            Arc::from(self.overflow)
        }
    }
}

/// Converts a `PlanConstant` into an [`ExactConstant`] matching `expected_kind`, returning `None`
/// for non-scalar or faulting constants (`Fraction`, `List`, `Map`, `Absent`).
fn exact_constant_from_plan_constant(
    constant: &PlanConstant,
    expected_kind: CellKind,
) -> Option<ExactConstant> {
    match (constant, expected_kind) {
        (PlanConstant::Number(PlanNumber::Whole(n)), CellKind::Number) => {
            Some(ExactConstant::Number(*n))
        }
        (PlanConstant::Text(text), CellKind::Flag) => {
            let bytes = text.as_ref().as_bytes();
            if bytes == FLAG_TRUE_BYTES {
                Some(ExactConstant::Flag(ExactFlag::True))
            } else if bytes == FLAG_FALSE_BYTES {
                Some(ExactConstant::Flag(ExactFlag::False))
            } else {
                None
            }
        }
        (PlanConstant::Text(text), CellKind::Symbol) => {
            Some(ExactConstant::Symbol(PatternText(Box::from(text.as_ref()))))
        }
        (
            PlanConstant::Number(_)
            | PlanConstant::Text(_)
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent,
            _,
        ) => None,
    }
}

/// Converts a constant `Select` item expression into an [`ExactConstant`] matching `expected_kind`.
fn exact_constant_from_expr(
    expr: &PlanExpression,
    expected_kind: CellKind,
) -> Option<ExactConstant> {
    match expr {
        PlanExpression::Number(PlanNumber::Whole(n)) if expected_kind == CellKind::Number => {
            Some(ExactConstant::Number(*n))
        }
        PlanExpression::Literal(constant) => {
            exact_constant_from_plan_constant(constant, expected_kind)
        }
        PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_)
        | PlanExpression::Or(_) => None,
    }
}

/// Resolves a `Select` item's constant value at `col_idx` when `node` is a listed `Select`.
fn select_made_constant(
    plan: &PreparedProgram,
    node: PlanNodeId,
    col_idx: Count,
    expected_kind: CellKind,
) -> Option<ExactConstant> {
    let SelectCall::Select(select) = SelectCall::from(PreparedNode::from((plan, node)).call) else {
        return None;
    };
    let SelectedColumns::Items(shared) = &select.columns else {
        return None;
    };
    let item = shared.as_ref().get(usize::from(col_idx))?;
    exact_constant_from_expr(&item.value, expected_kind)
}

/// Maximum nested `Union` depth allowed while tracing uniform column provenance.
const MAX_PROVENANCE_UNION_DEPTH: usize = 8_usize;

/// Borrowed plan and target offers for column provenance tracing.
#[derive(Clone, Copy)]
struct ProvenanceQuery<'a> {
    /// Prepared rule plan.
    plan: &'a PreparedProgram,
    /// Target offers for the active language.
    offers: &'a FxHashMap<Relation, TargetOffer>,
}

/// Catalog-backed exact analysis for witness preparation and root certification.
pub(super) struct ExactService<P> {
    /// Retained collaborators.
    policies: P,
}

impl<P> Debug for ExactService<P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ExactService))
            .finish_non_exhaustive()
    }
}

/// Session reader binding an [`ExactService`] owner to a language word classifier.
pub(super) struct ExactRequirementsReader<'a, P, W> {
    /// Borrowed exact analyzer owner.
    owner: &'a P,
    /// Target language identifier classifier.
    classifier: &'a W,
}

impl<'a, P, W> ExactRequirementsReader<'a, P, W> {
    /// Binds an exact analyzer owner and language identifier classifier.
    pub(super) fn with(owner: &'a P, classifier: &'a W) -> Self {
        Self { owner, classifier }
    }
}

impl<'a, P, W> From<(&'a P, &'a W)> for ExactRequirementsReader<'a, P, W> {
    fn from((owner, classifier): (&'a P, &'a W)) -> Self {
        Self::with(owner, classifier)
    }
}

/// Map a tree relation's physical column to its depth and output field.
fn tree_column(form: TreeForm, phys: ColumnNumber, kind: CellKind) -> Option<ExactColumn> {
    let (depth, field) = match form {
        TreeForm::Elements if u32::from(phys) == TREE_ID_COLUMN => {
            (TreeDepth(0_u8), ExactField::Location(LocationColumn::Node))
        }
        TreeForm::Elements if u32::from(phys) == TREE_KIND_COLUMN => {
            (TreeDepth(0_u8), ExactField::NodeKind)
        }
        TreeForm::Elements if u32::from(phys) == TREE_TEXT_COLUMN => {
            (TreeDepth(0_u8), ExactField::NodeText)
        }
        TreeForm::Edges if u32::from(phys) == EDGE_PARENT_COLUMN => {
            (TreeDepth(1_u8), ExactField::Location(LocationColumn::Node))
        }
        TreeForm::Edges if u32::from(phys) == EDGE_CHILD_COLUMN => {
            (TreeDepth(0_u8), ExactField::Location(LocationColumn::Node))
        }
        TreeForm::Elements | TreeForm::Places | TreeForm::Edges => {
            (TreeDepth(0_u8), field_from_cell_kind(kind))
        }
        TreeForm::TokenLinks => return None,
    };
    Some(ExactColumn { depth, field })
}

impl<Cat, Op, I> ExactService<ExactPolicies<Cat, Op, I>>
where
    I: Instruments,
    Cat: Catalog,
    Op: OperatorCatalog,
{
    /// Constructs an exact analyzer owning its `Catalog` and `OperatorCatalog` collaborators.
    #[must_use = "Pass the selected analyzer to the screen at construction."]
    pub(super) const fn new(catalog: Cat, operators: Op, instruments: I) -> Self {
        Self {
            policies: ExactPolicies {
                catalog,
                operators,
                instruments,
            },
        }
    }

    /// Derives an initial [`ExactRowState`] for an own-tree or elements/places leaf source.
    fn source_tree_exact_row(
        &self,
        relation: Relation,
        form: TreeForm,
        columns: &[ColumnNumber],
        node_domain: DomainId,
    ) -> Proof<ExactRowState> {
        let kinds = self.policies.catalog.kinds(relation);
        let col_count = if columns.is_empty() {
            kinds.len()
        } else {
            columns.len()
        };
        let mut cols = ExactColumnsBuf::default();
        let mut derivation = RowDerivation::Pure;
        for logical_idx in 0_usize..col_count {
            let Some(phys) = col_num_from_index(Count::from(logical_idx)).and_then(|logical| {
                Option::<ColumnNumber>::from(self.physical_column(columns, logical))
            }) else {
                return Proof::Unproven;
            };
            let Ok(phys_idx) = usize::try_from(u32::from(phys)) else {
                return Proof::Unproven;
            };
            let Some(&kind) = kinds.get(phys_idx) else {
                return Proof::Unproven;
            };
            let Some(column) = tree_column(form, phys, kind) else {
                return Proof::Unproven;
            };
            if column.field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(column);
        }
        Proof::Proven(ExactRowState {
            nodes: node_domain,
            guard: NEED_EMPTY,
            extra_facts: Box::new([]),
            columns: cols.into_arc(),
            derivation,
            distinct: Presence::Absent,
        })
    }

    /// Derives an initial [`ExactRowState`] for a unique-key catalog relation source.
    fn source_catalog_exact_row(
        &self,
        relation: Relation,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Proof<ExactRowState> {
        let Some(fact) = program
            .facts
            .iter()
            .find(|entry| entry.relation == relation)
        else {
            return Proof::Unproven;
        };
        if fact.exact != ExactEligibility::Eligible {
            return Proof::Unproven;
        }
        let Some(key_col) = fact.key_column else {
            return Proof::Unproven;
        };
        let kinds = self.policies.catalog.kinds(relation);
        let mut cols = ExactColumnsBuf::default();
        let mut derivation = RowDerivation::Pure;
        for (idx, &kind) in kinds.iter().enumerate() {
            let Some(col_num) = col_num_from_index(Count::from(idx)) else {
                return Proof::Unproven;
            };
            let field = match kind {
                CellKind::Node if col_num == key_col => ExactField::Location(LocationColumn::Node),
                CellKind::Node => ExactField::Other,
                other @ (CellKind::Symbol
                | CellKind::File
                | CellKind::Span
                | CellKind::Number
                | CellKind::Flag) => self.field_from_kind(other),
            };
            if field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(ExactColumn {
                depth: TreeDepth(0_u8),
                field,
            });
        }
        Proof::Proven(ExactRowState {
            nodes: node_domain,
            guard: NEED_EMPTY,
            extra_facts: Box::new([]),
            columns: cols.into_arc(),
            derivation,
            distinct: Presence::Absent,
        })
    }

    /// Traces `(node, input, column)` backwards through `ColumnOrigin::Input` hops to an own-tree
    /// `Elements` or `Edges` leaf, recording the exact `(node, input)` branch path and physical column.
    fn trace_tree_column_origin(
        &self,
        plan: &PreparedProgram,
        mut node: PlanNodeId,
        mut input: InputNumber,
        mut column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> Option<TreeColumnOrigin> {
        let mut visited = FxHashSet::default();
        let mut path = Vec::new();
        while visited.insert((node, input, column)) {
            path.push(BranchHop { node, input });
            let sources = PreparedNode::from((plan, node)).sources;
            match sources.get(usize::from(input)) {
                Some(BoundSource::Tree {
                    relation,
                    form: form @ (TreeForm::Elements | TreeForm::Edges),
                    columns,
                    ..
                }) => {
                    let expands = offers
                        .get(relation)
                        .map_or(Expansions::Included, |item| item.expands);
                    let own_tree = self
                        .policies
                        .catalog
                        .covers_own_tree_for(*relation, expands)
                        == TreeCoverage::OwnTree;
                    let is_node_table = own_tree
                        || matches!(
                            self.policies.catalog.fact_form(*relation),
                            FactForm::NodeTable(_)
                        );
                    if !is_node_table {
                        return None;
                    }
                    let physical =
                        Option::<ColumnNumber>::from(map_physical_column(columns, column))?;
                    return Some(TreeColumnOrigin {
                        path,
                        form: *form,
                        physical,
                    });
                }
                Some(BoundSource::Node(upstream)) => {
                    let up_summary = PreparedNode::from((plan, *upstream)).summary;
                    let Ok(col_idx) = usize::try_from(u32::from(column)) else {
                        return None;
                    };
                    match up_summary.columns.get(col_idx) {
                        Some(ColumnOrigin::Input {
                            input: up_in,
                            column: up_col,
                        }) => {
                            node = *upstream;
                            input = *up_in;
                            column = *up_col;
                        }
                        Some(ColumnOrigin::Made) | None => return None,
                    }
                }
                Some(
                    BoundSource::Catalog { .. }
                    | BoundSource::Tree {
                        form: TreeForm::Places | TreeForm::TokenLinks,
                        ..
                    }
                    | BoundSource::Other,
                )
                | None => return None,
            }
        }
        None
    }

    /// Looks up the language-declared source-word [`Spelling`] for a catalog column, when declared.
    fn declared_word_spelling(
        &self,
        relation: Relation,
        column: ColumnNumber,
        word_columns: &[DeclaredColumn],
    ) -> Option<Spelling> {
        if word_columns.is_empty() {
            return None;
        }
        let Ok(col_idx) = usize::try_from(u32::from(column)) else {
            return None;
        };
        let rel_col = *self.policies.catalog.columns(relation).get(col_idx)?;
        let rel_name = self.policies.catalog.name(relation);
        let col_name = self.policies.catalog.column_name(rel_col);
        word_columns
            .iter()
            .find(|decl| decl.relation == rel_name && decl.column == col_name)
            .map(|decl| decl.spelling)
    }

    /// Collects shape and word clauses from `node`'s static `StepSummary::tests`.
    fn append_step_test_clauses(
        &self,
        ctx: ClauseCollectionInput<'_>,
        node: PlanNodeId,
        tests: &[StepTest],
        out: &mut CollectedClauses,
    ) {
        for test in tests {
            if test.literals.is_empty() {
                continue;
            }
            if test.function == Function::EndsWith {
                let provenance =
                    self.trace_provenance(ctx.plan, node, test.input, test.column, ctx.offers);
                if let ColumnProvenance::FactColumn { relation, column } = provenance
                    && let Some(Spelling::LastSegment(sep)) =
                        self.declared_word_spelling(relation, column, ctx.word_columns)
                    && let Some(clause) = Option::from(ends_with_last_segment_proof(
                        ctx.symbols,
                        &test.literals,
                        sep,
                    ))
                {
                    out.words &= &ClauseList::singleton(clause);
                    out.word_origin = WordClauseOrigin::FactColumn;
                }
                continue;
            }
            if test.function != Function::GlobAny {
                continue;
            }
            let provenance =
                self.trace_provenance(ctx.plan, node, test.input, test.column, ctx.offers);
            match provenance {
                ColumnProvenance::SyntaxKind => {
                    if let Some(clause) =
                        plain_prefixed_clause(&test.literals, ctx.symbols, ShapePrefix::Kind)
                    {
                        out.shape &= &ClauseList::singleton(clause);
                    }
                }
                ColumnProvenance::ChildField => {
                    if let Some(clause) =
                        plain_prefixed_clause(&test.literals, ctx.symbols, ShapePrefix::Field)
                    {
                        out.shape &= &ClauseList::singleton(clause);
                    }
                }
                ColumnProvenance::SourceText => {
                    if let Some(clause) = Option::from(plain_spelled_proof(
                        ctx.symbols,
                        &test.literals,
                        Spelling::Whole,
                    )) {
                        out.words &= &ClauseList::singleton(clause);
                    }
                }
                ColumnProvenance::FactColumn { relation, column } => {
                    if let Some(spelling) =
                        self.declared_word_spelling(relation, column, ctx.word_columns)
                        && let Some(clause) =
                            Option::from(plain_spelled_proof(ctx.symbols, &test.literals, spelling))
                    {
                        out.words &= &ClauseList::singleton(clause);
                        out.word_origin = WordClauseOrigin::FactColumn;
                    }
                }
                ColumnProvenance::Other => {}
            }
        }
    }

    /// Classifies whether `node` is a single-input identity-preserving step allowed to propagate exact rows.
    fn identity_preservation(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
    ) -> IdentityPreservation {
        let call = PreparedNode::from((plan, node)).call;
        match self.policies.operators.name(call) {
            OperatorName::Project | OperatorName::Order | OperatorName::Extend => {
                IdentityPreservation::Preserving
            }
            OperatorName::Antijoin
            | OperatorName::AsOf
            | OperatorName::Axis
            | OperatorName::Base
            | OperatorName::Capture
            | OperatorName::Closure
            | OperatorName::Cycles
            | OperatorName::Difference
            | OperatorName::FitsRendered
            | OperatorName::Follow
            | OperatorName::GroupCount
            | OperatorName::GroupDigest
            | OperatorName::GroupMax
            | OperatorName::GroupMin
            | OperatorName::GroupOrdinal
            | OperatorName::Intersection
            | OperatorName::Join
            | OperatorName::OrderedDfs
            | OperatorName::OrderedMatch
            | OperatorName::Prefixes
            | OperatorName::Rank
            | OperatorName::RenderSyntax
            | OperatorName::Replace
            | OperatorName::Rows
            | OperatorName::Select
            | OperatorName::SourceMatches
            | OperatorName::SpanBetween
            | OperatorName::SpanBounds
            | OperatorName::SubtreeClass
            | OperatorName::Union
            | OperatorName::Words
            | OperatorName::Worklist => IdentityPreservation::NonPreserving,
        }
    }

    /// Traces `(input, column)` of `node` through `ColumnOrigin` hops and uniform `Union` branches
    /// to prove source or fact origin.
    fn trace_provenance(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> ColumnProvenance {
        let mut active = FxHashSet::default();
        self.trace_provenance_with(
            ProvenanceQuery { plan, offers },
            node,
            input,
            column,
            &mut active,
            Count::from(0_usize),
        )
    }

    /// Classifies a `TreeForm::Elements` or `TreeForm::Edges` source column's provenance.
    fn trace_tree_source_provenance(
        &self,
        offers: &FxHashMap<Relation, TargetOffer>,
        relation: Relation,
        form: TreeForm,
        columns: &[ColumnNumber],
        column: ColumnNumber,
    ) -> ColumnProvenance {
        let expands = offers
            .get(&relation)
            .map_or(Expansions::Included, |item| item.expands);
        let own_tree =
            self.policies.catalog.covers_own_tree_for(relation, expands) == TreeCoverage::OwnTree;
        let is_node_table = own_tree
            || matches!(
                self.policies.catalog.fact_form(relation),
                FactForm::NodeTable(_)
            );
        let Some(phys) = Option::<ColumnNumber>::from(map_physical_column(columns, column)) else {
            return ColumnProvenance::Other;
        };
        match form {
            TreeForm::Elements if is_node_table && phys == ColumnNumber::from(TREE_KIND_COLUMN) => {
                ColumnProvenance::SyntaxKind
            }
            TreeForm::Elements if own_tree && phys == ColumnNumber::from(TREE_TEXT_COLUMN) => {
                ColumnProvenance::SourceText
            }
            TreeForm::Edges if is_node_table && phys == ColumnNumber::from(EDGE_FIELD_COLUMN) => {
                ColumnProvenance::ChildField
            }
            TreeForm::Elements | TreeForm::Edges | TreeForm::Places | TreeForm::TokenLinks => {
                ColumnProvenance::Other
            }
        }
    }

    /// Recursively traces `(node, input, column)` through `ColumnOrigin::Input` hops and
    /// uniform `Union` branches while preventing cycles with `active`.
    fn trace_provenance_with(
        &self,
        query: ProvenanceQuery<'_>,
        mut node: PlanNodeId,
        mut input: InputNumber,
        mut column: ColumnNumber,
        active: &mut FxHashSet<(PlanNodeId, InputNumber, ColumnNumber)>,
        union_depth: Count,
    ) -> ColumnProvenance {
        let mut trail = Vec::new();
        let mut result = ColumnProvenance::Other;
        while active.insert((node, input, column)) {
            trail.push((node, input, column));
            let sources = PreparedNode::from((query.plan, node)).sources;
            match sources.get(usize::from(input)) {
                Some(BoundSource::Tree {
                    relation,
                    form: form @ (TreeForm::Elements | TreeForm::Edges),
                    columns,
                    ..
                }) => {
                    result = self.trace_tree_source_provenance(
                        query.offers,
                        *relation,
                        *form,
                        columns,
                        column,
                    );
                    break;
                }
                Some(BoundSource::Catalog { relation, .. }) => {
                    result = ColumnProvenance::FactColumn {
                        relation: *relation,
                        column,
                    };
                    break;
                }
                Some(BoundSource::Node(upstream)) => {
                    let up_prepared = PreparedNode::from((query.plan, *upstream));
                    let Ok(col_idx) = usize::try_from(u32::from(column)) else {
                        break;
                    };
                    match up_prepared.summary.columns.get(col_idx) {
                        Some(ColumnOrigin::Input {
                            input: up_in,
                            column: up_col,
                        }) => {
                            node = *upstream;
                            input = *up_in;
                            column = *up_col;
                        }
                        Some(ColumnOrigin::Made)
                            if self.policies.operators.name(up_prepared.call)
                                == OperatorName::Union
                                && !up_prepared.sources.is_empty()
                                && usize::from(union_depth) < MAX_PROVENANCE_UNION_DEPTH =>
                        {
                            let next_depth =
                                Count::from(usize::from(union_depth).saturating_add(1_usize));
                            let first = self.trace_provenance_with(
                                query,
                                *upstream,
                                InputNumber::from(0_usize),
                                column,
                                active,
                                next_depth,
                            );
                            if first != ColumnProvenance::Other {
                                let all_same = (1_usize..up_prepared.sources.len()).all(|branch| {
                                    self.trace_provenance_with(
                                        query,
                                        *upstream,
                                        InputNumber::from(branch),
                                        column,
                                        active,
                                        next_depth,
                                    ) == first
                                });
                                if all_same {
                                    result = first;
                                }
                            }
                            break;
                        }
                        Some(ColumnOrigin::Made) | None => break,
                    }
                }
                Some(
                    BoundSource::Tree {
                        form: TreeForm::Places | TreeForm::TokenLinks,
                        ..
                    }
                    | BoundSource::Other,
                )
                | None => break,
            }
        }
        for key in trail {
            let _removed = active.remove(&key);
        }
        result
    }

    /// Walks a rule's prepared graph to derive conjunctive/disjunctive shape and word clauses.
    fn collect_rule_clauses_with(
        &self,
        ctx: ClauseCollectionInput<'_>,
        node: PlanNodeId,
        memo: &mut FxHashMap<PlanNodeId, CollectedClauses>,
        active: &mut FxHashSet<PlanNodeId>,
    ) -> CollectedClauses {
        if let Some(cached) = memo.get(&node) {
            return cached.clone();
        }
        if !active.insert(node) {
            return CollectedClauses::default();
        }
        let sources = PreparedNode::from((ctx.plan, node)).sources;
        let summary = PreparedNode::from((ctx.plan, node)).summary;
        let mut out = match &summary.gate {
            Gate::Always => CollectedClauses::default(),
            Gate::AllOf(required) => {
                let mut acc = CollectedClauses::default();
                for &input_num in &required.0 {
                    if let Some(BoundSource::Node(upstream)) = sources.get(usize::from(input_num)) {
                        let sub = self.collect_rule_clauses_with(ctx, *upstream, memo, active);
                        acc.shape &= &sub.shape;
                        acc.words &= &sub.words;
                        if !sub.words.items.is_empty() {
                            acc.word_origin = combine_word_origin(acc.word_origin, sub.word_origin);
                        }
                    }
                }
                acc
            }
            Gate::AnyOf(branches) => {
                let mut iter = branches.0.iter();
                let Some(&first_num) = iter.next() else {
                    let _removed = active.remove(&node);
                    let _old = memo.insert(node, CollectedClauses::default());
                    return CollectedClauses::default();
                };
                let mut acc = match sources.get(usize::from(first_num)) {
                    Some(BoundSource::Node(upstream)) => {
                        self.collect_rule_clauses_with(ctx, *upstream, memo, active)
                    }
                    Some(
                        BoundSource::Tree { .. } | BoundSource::Catalog { .. } | BoundSource::Other,
                    )
                    | None => CollectedClauses::default(),
                };
                for &branch_num in iter {
                    let sub = match sources.get(usize::from(branch_num)) {
                        Some(BoundSource::Node(upstream)) => {
                            self.collect_rule_clauses_with(ctx, *upstream, memo, active)
                        }
                        Some(
                            BoundSource::Tree { .. }
                            | BoundSource::Catalog { .. }
                            | BoundSource::Other,
                        )
                        | None => CollectedClauses::default(),
                    };
                    acc.shape = &acc.shape | &sub.shape;
                    acc.words = &acc.words | &sub.words;
                    acc.word_origin = if acc.words.items.is_empty() {
                        WordClauseOrigin::SourceText
                    } else {
                        combine_word_origin(acc.word_origin, sub.word_origin)
                    };
                }
                acc
            }
        };
        self.append_step_test_clauses(ctx, node, &summary.tests, &mut out);
        let _removed = active.remove(&node);
        let _old = memo.insert(node, out.clone());
        out
    }

    /// Derives unfiltered unbound content clauses for one loaded rule against `target`.
    fn derive_raw_rule_requirements(
        &self,
        programs: &Programs,
        rule: RuleOrdinal,
        target: ScreenTarget<'_>,
    ) -> RawRuleRequirements {
        let ScreenTarget::Claimed(language) = target else {
            return RawRuleRequirements::default();
        };
        let Ok(plan) = ProgramPlanView::from((programs, rule)).0 else {
            return RawRuleRequirements::default();
        };
        let symbols = ProgramSymbolsView::from(programs).0;
        let Ok(emit) = ProgramEmitView::from((programs, rule)).0 else {
            return RawRuleRequirements::default();
        };
        let root_node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(0_u32));
        let offers = language_offers(language);
        let collected = self.collect_rule_clauses_with(
            ClauseCollectionInput {
                plan,
                symbols,
                offers: &offers,
                word_columns: language.word_columns,
            },
            root_node,
            &mut FxHashMap::default(),
            &mut FxHashSet::default(),
        );
        if collected.shape.items.is_empty() && collected.words.items.is_empty() {
            return RawRuleRequirements::default();
        }
        let mut candidate_words: Vec<ClauseSpelling> = collected
            .words
            .items
            .iter()
            .flat_map(|clause| clause.0.iter().cloned())
            .collect();
        candidate_words.sort_unstable();
        candidate_words.dedup();
        let unfiltered = Arc::new(RuleRequirements {
            unsatisfiable: UnsatisfiableFlag::Satisfiable,
            shape: collected.shape,
            words: collected.words,
            word_origin: collected.word_origin,
        });
        RawRuleRequirements {
            unfiltered,
            candidate_words: candidate_words.into_boxed_slice(),
        }
    }
}

/// Builds a one-clause filtered requirement view when a classifier rejects at least one spelling.
fn build_filtered_requirements(
    raw: &RawRuleRequirements,
    forms: &[WordForm],
) -> Arc<RuleRequirements> {
    if forms.iter().all(|&form| form == WordForm::Identifier) {
        return Arc::clone(&raw.unfiltered);
    }
    let mut kept_words = ClauseList::default();
    for clause in &raw.unfiltered.words.items {
        let all_allowed =
            clause
                .0
                .iter()
                .all(|word| match raw.candidate_words.binary_search(word) {
                    Ok(idx) => forms
                        .get(idx)
                        .is_some_and(|&form| form == WordForm::Identifier),
                    Err(_) => false,
                });
        if all_allowed {
            kept_words &= clause.clone();
        }
    }
    Arc::new(RuleRequirements {
        unsatisfiable: raw.unfiltered.unsatisfiable,
        shape: raw.unfiltered.shape.clone(),
        words: kept_words,
        word_origin: raw.unfiltered.word_origin,
    })
}

/// Indexes a 16-way wait-free radix node without slice indexing or panics.
fn radix_slot<T>(slots: &[OnceLock<T>; OVERFLOW_RADIX_SLOTS], nibble: Count) -> &OnceLock<T> {
    let [
        s0,
        s1,
        s2,
        s3,
        s4,
        s5,
        s6,
        s7,
        s8,
        s9,
        s10,
        s11,
        s12,
        s13,
        s14,
        s15,
    ] = slots;
    match usize::from(nibble) {
        0_usize => s0,
        1_usize => s1,
        2_usize => s2,
        3_usize => s3,
        4_usize => s4,
        5_usize => s5,
        6_usize => s6,
        7_usize => s7,
        8_usize => s8,
        9_usize => s9,
        10_usize => s10,
        11_usize => s11,
        12_usize => s12,
        13_usize => s13,
        14_usize => s14,
        _ => s15,
    }
}

/// Returns the dense paged slot (or wait-free radix overflow slot) for `rule`.
fn rule_cache_slot(cache: &ScreenRequirements, rule: RuleOrdinal) -> &RuleCacheSlot {
    let rule_idx = usize::try_from(u32::from(rule)).unwrap_or(usize::MAX);
    let page_idx = rule_idx / REQUIREMENT_PAGE_RULES;
    let slot_idx = rule_idx % REQUIREMENT_PAGE_RULES;
    if let Some(page_cell) = cache.pages.get(page_idx) {
        let page = page_cell.get_or_init(|| Box::new(array::from_fn(|_| RuleCacheSlot::default())));
        if let Some(slot) = page.get(slot_idx) {
            return slot;
        }
    }
    let mut key = u32::from(rule).saturating_sub(
        u32::try_from(REQUIREMENT_RULE_PAGES * REQUIREMENT_PAGE_RULES).unwrap_or(u32::MAX),
    );
    let mut node = cache
        .overflow
        .get_or_init(|| Box::new(OverflowRuleMap::default()));
    loop {
        let nibble = Count::from(usize::try_from(key & OVERFLOW_RADIX_MASK).unwrap_or(0_usize));
        key >>= OVERFLOW_RADIX_BITS;
        if key == 0_u32 {
            return radix_slot(&node.direct, nibble)
                .get_or_init(|| Box::new(RuleCacheSlot::default()));
        }
        node = radix_slot(&node.next, nibble).get_or_init(|| Box::new(OverflowRuleMap::default()));
    }
}

/// Returns the write-once raw requirement cell inside `slot` for `target`.
fn raw_target_cell<'a>(
    slot: &'a RuleCacheSlot,
    target: ScreenTarget<'_>,
) -> &'a OnceLock<Arc<RawRuleRequirements>> {
    let ScreenTarget::Claimed(lang) = target else {
        return &slot.unclaimed;
    };
    let lang_idx = usize::try_from(u32::from(lang.language)).unwrap_or(usize::MAX);
    if lang_idx < REQUIREMENT_LANGUAGE_SLOTS {
        let dense = slot
            .languages
            .get_or_init(|| Box::new(array::from_fn(|_| OnceLock::new())));
        if let Some(cell) = dense.get(lang_idx) {
            return cell;
        }
    }
    let mut key = u32::from(lang.language)
        .saturating_sub(u32::try_from(REQUIREMENT_LANGUAGE_SLOTS).unwrap_or(u32::MAX));
    let mut node = slot
        .extra_languages
        .get_or_init(|| Box::new(OverflowTargetMap::default()));
    loop {
        let nibble = Count::from(usize::try_from(key & OVERFLOW_RADIX_MASK).unwrap_or(0_usize));
        key >>= OVERFLOW_RADIX_BITS;
        if key == 0_u32 {
            return radix_slot(&node.direct, nibble);
        }
        node =
            radix_slot(&node.next, nibble).get_or_init(|| Box::new(OverflowTargetMap::default()));
    }
}

/// Builds one wildcard-free prefixed shape clause (`k:<kind>` or `f:<field>`) from `literals`.
fn plain_prefixed_clause(
    literals: &[TextId],
    symbols: &FrozenDictionary,
    tag: ShapePrefix,
) -> Option<RawClause> {
    let prefix = match tag {
        ShapePrefix::Kind => KIND_PREFIX,
        ShapePrefix::Field => FIELD_PREFIX,
    };
    let mut alts = BTreeSet::new();
    for &word_id in literals {
        let text = TextBytes::from(&symbols[word_id]);
        let bytes: &[u8] = text.into();
        let Ok(spelling) = core::str::from_utf8(bytes) else {
            return None;
        };
        if spelling.is_empty() || is_wildcard_free(text) != Presence::Present {
            return None;
        }
        let mut tagged = String::with_capacity(prefix.len().saturating_add(spelling.len()));
        tagged.push_str(prefix);
        tagged.push_str(spelling);
        let _inserted = alts.insert(ClauseSpelling(tagged.into_boxed_str()));
    }
    if alts.is_empty() {
        None
    } else {
        Some(RawClause(Arc::new(alts)))
    }
}

impl<Cat: Catalog, Op, I> RelationFactsServicePort for ExactService<ExactPolicies<Cat, Op, I>> {
    /// Returns the row scope of `relation`.
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.policies.catalog.scope_of(relation)
    }

    /// Returns the fact form of `relation`.
    fn fact_form(&self, relation: Relation) -> FactForm {
        self.policies.catalog.fact_form(relation)
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> SourceMetadataServicePort
    for ExactService<ExactPolicies<Cat, Op, I>>
{
    /// Resolves the [`OperatorName`] of `call` via the owned `OperatorCatalog`.
    fn operator_name(&self, call: &OperatorCall) -> OperatorName {
        self.policies.operators.name(call)
    }

    /// Reports whether `relation` covers the file's own syntax tree under `expands`.
    fn covers_own_tree(&self, relation: Relation, expands: Expansions) -> TreeCoverage {
        self.policies.catalog.covers_own_tree_for(relation, expands)
    }

    /// Returns the tree reading form of `relation`.
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.policies.catalog.tree_reading(relation)
    }

    /// Resolves the physical key column ordinal for a keyed filled relation, when present.
    fn key_column_for(&self, relation: Relation, form: FactForm) -> FactKeyColumn {
        match form {
            FactForm::Filled {
                key: FilledKey::Unique(col) | FilledKey::Many(col),
                ..
            } => {
                let Some(pos) = self
                    .policies
                    .catalog
                    .columns(relation)
                    .iter()
                    .position(|&candidate| candidate == col)
                else {
                    return FactKeyColumn::Unindexed;
                };
                match u32::try_from(pos) {
                    Ok(val) => FactKeyColumn::Indexed(ColumnNumber::from(val)),
                    Err(_) => FactKeyColumn::Unindexed,
                }
            }
            FactForm::Filled {
                key: FilledKey::Whole,
                ..
            }
            | FactForm::NodeTable(_) => FactKeyColumn::Unindexed,
        }
    }
}

/// Flattens top-level `PlanExpression::And` conjuncts into `out`.
fn flatten_and_conjuncts<'a>(expr: &'a PlanExpression, out: &mut Vec<&'a PlanExpression>) {
    match expr {
        PlanExpression::And(pair) => {
            flatten_and_conjuncts(&pair.left, out);
            flatten_and_conjuncts(&pair.right, out);
        }
        PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_)
        | PlanExpression::Or(_) => out.push(expr),
    }
}

/// Checks whether a 2-source `Select` equates the `span` columns of `test_tail` and `dom_tail`.
fn is_span_equated_select<Cat, Op, I>(
    exact: &ExactService<ExactPolicies<Cat, Op, I>>,
    plan: &PreparedProgram,
    join_node: PlanNodeId,
    test_tail: &[BranchHop],
    dom_tail: &[BranchHop],
    offers: &FxHashMap<Relation, TargetOffer>,
) -> Presence
where
    Cat: Catalog,
    Op: OperatorCatalog,
    I: Instruments,
{
    let prepared = PreparedNode::from((plan, join_node));
    if !matches!(prepared.summary.gate, Gate::AllOf(_)) || prepared.sources.len() != 2_usize {
        return Presence::Absent;
    }
    let SelectCall::Select(select) = SelectCall::from(prepared.call) else {
        return Presence::Absent;
    };
    let RowCondition::Tested(cond) = &select.condition else {
        return Presence::Absent;
    };
    let (Some(test_hop), Some(dom_hop)) = (test_tail.first(), dom_tail.first()) else {
        return Presence::Absent;
    };
    let mut conjuncts = Vec::new();
    flatten_and_conjuncts(cond.as_ref(), &mut conjuncts);
    for expr in conjuncts {
        let PlanExpression::Compare(cmp) = expr else {
            continue;
        };
        if cmp.comparator != Comparator::Equal {
            continue;
        }
        let (PlanExpression::Column(left_col), PlanExpression::Column(right_col)) =
            (cmp.left.as_ref(), cmp.right.as_ref())
        else {
            continue;
        };
        let (Some((l_in, l_col, l_kind)), Some((r_in, r_col, r_kind))) = (
            resolve_select_span_col(exact, plan, select, prepared.sources, left_col),
            resolve_select_span_col(exact, plan, select, prepared.sources, right_col),
        ) else {
            continue;
        };
        if l_kind != CellKind::Span || r_kind != CellKind::Span || l_in == r_in {
            continue;
        }
        let pair = if l_in == test_hop.input && r_in == dom_hop.input {
            Some((l_col, r_col))
        } else if r_in == test_hop.input && l_in == dom_hop.input {
            Some((r_col, l_col))
        } else {
            None
        };
        let Some((test_span_col, dom_span_col)) = pair else {
            continue;
        };
        let (Some(t_span), Some(d_span)) = (
            exact.trace_tree_column_origin(plan, join_node, test_hop.input, test_span_col, offers),
            exact.trace_tree_column_origin(plan, join_node, dom_hop.input, dom_span_col, offers),
        ) else {
            continue;
        };
        if t_span.form == TreeForm::Elements
            && d_span.form == TreeForm::Elements
            && t_span.physical == ColumnNumber::from(TREE_SPAN_COLUMN)
            && d_span.physical == ColumnNumber::from(TREE_SPAN_COLUMN)
            && t_span.path.as_slice() == test_tail
            && d_span.path.as_slice() == dom_tail
        {
            return Presence::Present;
        }
    }
    Presence::Absent
}

/// Resolves one `ExpressionColumn` inside `select` against `sources`, returning `None` if ambiguous.
fn resolve_select_span_col<Cat, Op, I>(
    exact: &ExactService<ExactPolicies<Cat, Op, I>>,
    plan: &PreparedProgram,
    select: &SelectArguments,
    sources: &[BoundSource],
    col_ref: &ExpressionColumn,
) -> Option<(InputNumber, ColumnNumber, CellKind)>
where
    Cat: Catalog,
    Op: OperatorCatalog,
    I: Instruments,
{
    let mut found: Option<(InputNumber, ColumnNumber, CellKind)> = None;
    for (idx, (sel_src, bound_src)) in select.sources.iter().zip(sources.iter()).enumerate() {
        let alias_matches = match (&col_ref.alias, &sel_src.alias) {
            (SourceAlias::Unwritten, _) => true,
            (SourceAlias::Written(_), SourceAlias::Unwritten) => sources.len() == 1_usize,
            (left_alias, right_alias) => left_alias == right_alias,
        };
        if !alias_matches {
            continue;
        }
        if let Proof::Proven(info) = exact.find_source_column(plan, bound_src, &col_ref.column) {
            if found.is_some() {
                return None;
            }
            found = Some((InputNumber::from(idx), info.column, info.kind));
        }
    }
    found
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> ColumnAnalysisServicePort
    for ExactService<ExactPolicies<Cat, Op, I>>
{
    /// Resolves a column named `name` on `source`, returning its logical column ordinal and [`CellKind`].
    fn find_source_column(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        name: &ColumnName,
    ) -> Proof<SourceColumnInfo> {
        let expected = name.as_ref();
        let resolved = match source {
            BoundSource::Node(upstream) => {
                let cols = Shape::as_ref(PreparedNode::from((plan, *upstream)).shape);
                cols.iter().enumerate().find_map(|(idx, col)| {
                    if col.name.as_ref() == expected {
                        col_num_from_index(Count::from(idx)).map(|column| SourceColumnInfo {
                            column,
                            kind: col.kind,
                        })
                    } else {
                        None
                    }
                })
            }
            BoundSource::Catalog { relation, .. } => {
                let cols = self.policies.catalog.columns(*relation);
                let kinds = self.policies.catalog.kinds(*relation);
                cols.iter().enumerate().find_map(|(idx, &col)| {
                    if <&str>::from(self.policies.catalog.column_name(col)) == expected {
                        let kind = *kinds.get(idx)?;
                        col_num_from_index(Count::from(idx))
                            .map(|column| SourceColumnInfo { column, kind })
                    } else {
                        None
                    }
                })
            }
            BoundSource::Tree {
                relation, columns, ..
            } => {
                let cols = self.policies.catalog.columns(*relation);
                let kinds = self.policies.catalog.kinds(*relation);
                if columns.is_empty() {
                    cols.iter().enumerate().find_map(|(idx, &col)| {
                        if <&str>::from(self.policies.catalog.column_name(col)) == expected {
                            let kind = *kinds.get(idx)?;
                            col_num_from_index(Count::from(idx))
                                .map(|column| SourceColumnInfo { column, kind })
                        } else {
                            None
                        }
                    })
                } else {
                    columns.iter().enumerate().find_map(|(logical_idx, &phys)| {
                        let Ok(phys_idx) = usize::try_from(u32::from(phys)) else {
                            return None;
                        };
                        let &col = cols.get(phys_idx)?;
                        if <&str>::from(self.policies.catalog.column_name(col)) == expected {
                            let kind = *kinds.get(phys_idx)?;
                            col_num_from_index(Count::from(logical_idx))
                                .map(|column| SourceColumnInfo { column, kind })
                        } else {
                            None
                        }
                    })
                }
            }
            BoundSource::Other => None,
        };
        match resolved {
            Some(value) => Proof::Proven(value),
            None => Proof::Unproven,
        }
    }

    /// Reads the cell kind of `column` from `source`'s input shape rather than the consumer's output shape.
    fn input_column_kind(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        column: ColumnNumber,
    ) -> Proof<CellKind> {
        let Ok(idx) = usize::try_from(u32::from(column)) else {
            return Proof::Unproven;
        };
        let resolved = match source {
            BoundSource::Node(upstream) => {
                let cols = Shape::as_ref(PreparedNode::from((plan, *upstream)).shape);
                cols.get(idx).map(|col| col.kind)
            }
            BoundSource::Catalog { relation, .. } => {
                self.policies.catalog.kinds(*relation).get(idx).copied()
            }
            BoundSource::Tree {
                relation, columns, ..
            } => {
                let Some(phys) =
                    Option::<ColumnNumber>::from(self.physical_column(columns, column))
                else {
                    return Proof::Unproven;
                };
                let Ok(phys_idx) = usize::try_from(u32::from(phys)) else {
                    return Proof::Unproven;
                };
                self.policies
                    .catalog
                    .kinds(*relation)
                    .get(phys_idx)
                    .copied()
            }
            BoundSource::Other => None,
        };
        match resolved {
            Some(value) => Proof::Proven(value),
            None => Proof::Unproven,
        }
    }

    /// Traces `(input, column)` of `node` through `ColumnOrigin` to prove source-text or fact origin.
    fn trace_column_provenance(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> ColumnProvenance {
        self.trace_provenance(plan, node, input, column, offers)
    }

    /// Checks whether `test_column` and `anchor` (`domain` or own-tree `Elements` fallback `anchor`)
    /// on `(node, input)` trace along the exact same upstream branch path to the same own-tree row.
    fn domain_column_alignment(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        test_column: ColumnNumber,
        anchor: NodeColumnAnchor,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> DomainColumnAlignment {
        let Some(test_origin) =
            self.trace_tree_column_origin(plan, node, input, test_column, offers)
        else {
            return DomainColumnAlignment::Different;
        };
        if let Some(dom_col) = anchor.domain {
            let Some(dom_origin) =
                self.trace_tree_column_origin(plan, node, input, dom_col, offers)
            else {
                return DomainColumnAlignment::Different;
            };
            if test_origin.form != dom_origin.form {
                return DomainColumnAlignment::Different;
            }
            if test_origin.path != dom_origin.path {
                if test_origin.form == TreeForm::Elements
                    && dom_origin.physical == ColumnNumber::from(TREE_ID_COLUMN)
                {
                    let div = test_origin
                        .path
                        .iter()
                        .zip(dom_origin.path.iter())
                        .position(|(lhs, rhs)| lhs != rhs);
                    if let Some(idx) = div
                        && let (Some(t_tail), Some(d_tail)) =
                            (test_origin.path.get(idx..), dom_origin.path.get(idx..))
                        && let (Some(t_first), Some(d_first)) = (t_tail.first(), d_tail.first())
                        && t_first.node == d_first.node
                        && is_span_equated_select(self, plan, t_first.node, t_tail, d_tail, offers)
                            == Presence::Present
                    {
                        return DomainColumnAlignment::SameSpan;
                    }
                }
                return DomainColumnAlignment::Different;
            }
            return match test_origin.form {
                TreeForm::Elements if dom_origin.physical == ColumnNumber::from(TREE_ID_COLUMN) => {
                    DomainColumnAlignment::SameNode
                }
                TreeForm::Edges if dom_origin.physical == ColumnNumber::from(EDGE_CHILD_COLUMN) => {
                    DomainColumnAlignment::SameNode
                }
                TreeForm::Edges
                    if dom_origin.physical == ColumnNumber::from(EDGE_PARENT_COLUMN) =>
                {
                    DomainColumnAlignment::EdgeParent
                }
                TreeForm::Elements | TreeForm::Edges | TreeForm::Places | TreeForm::TokenLinks => {
                    DomainColumnAlignment::Different
                }
            };
        }
        let Some(anchor_col) = anchor.anchor else {
            return DomainColumnAlignment::Different;
        };
        let Some(anchor_origin) =
            self.trace_tree_column_origin(plan, node, input, anchor_col, offers)
        else {
            return DomainColumnAlignment::Different;
        };
        if test_origin.form == TreeForm::Elements
            && anchor_origin.form == TreeForm::Elements
            && test_origin.path == anchor_origin.path
        {
            DomainColumnAlignment::SameNode
        } else {
            DomainColumnAlignment::Different
        }
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> RuleClausesServicePort
    for ExactService<ExactPolicies<Cat, Op, I>>
{
    type Clauses<'a, W>
        = ExactRequirementsReader<'a, Self, W>
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;

    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive shape and word clauses.
    fn collect_rule_clauses(
        &self,
        ctx: ClauseCollectionInput<'_>,
        node: PlanNodeId,
        memo: &mut FxHashMap<PlanNodeId, CollectedClauses>,
        active: &mut FxHashSet<PlanNodeId>,
    ) -> CollectedClauses {
        self.collect_rule_clauses_with(ctx, node, memo, active)
    }
}

impl<P, W: SourceWordsServicePort> ExactRequirementsReader<'_, P, W> {
    /// Filters the cached raw word clauses for one rule using this reader's bound classifier.
    fn filter_word_clauses(&self, raw: &RawRuleRequirements) -> Arc<RuleRequirements> {
        let words = &raw.candidate_words;
        if words.is_empty() {
            return Arc::clone(&raw.unfiltered);
        }
        let word_count = words.len();
        if word_count <= INLINE_WORD_CLASSIFY_CAP {
            let mut names = [NameText::from(EMPTY_NAME); INLINE_WORD_CLASSIFY_CAP];
            let mut forms = [WordForm::NotIdentifier; INLINE_WORD_CLASSIFY_CAP];
            for (slot, word) in names.iter_mut().zip(words.iter()) {
                *slot = NameText::from(word.0.as_ref());
            }
            if let (Some(name_slice), Some(form_slice)) =
                (names.get(..word_count), forms.get_mut(..word_count))
            {
                self.classifier.classify(name_slice, form_slice);
                return build_filtered_requirements(raw, form_slice);
            }
        }
        let names: Vec<NameText<'_>> = words
            .iter()
            .map(|word| NameText::from(word.0.as_ref()))
            .collect();
        let mut forms = vec![WordForm::NotIdentifier; word_count];
        self.classifier.classify(&names, &mut forms);
        build_filtered_requirements(raw, &forms)
    }
    /// Derives per-crossing unbound prerequisites for one `RuleCut::Split` binding.
    ///
    /// Returns an empty slice unless `split.crossing` is non-empty AND every single crossing has
    /// at least one file-local shape or word clause (or is unsatisfiable).
    fn derive_split_crossing_requirements(
        &self,
        programs: &Programs,
        bound: &BoundPrograms,
        binding: BindingNumber,
        split: &Cut,
        target: ScreenTarget<'_>,
    ) -> Box<[RuleRequirements]>
    where
        P: RuleClausesServicePort,
    {
        let ScreenTarget::Claimed(language) = target else {
            return Box::new([]);
        };
        if split.crossing.is_empty() {
            return Box::new([]);
        }
        let plan = BoundPlanView::from(bound).0;
        let symbols = ProgramSymbolsView::from(programs).0;
        let offers = language_offers(language);
        let ctx = ClauseCollectionInput {
            plan,
            symbols,
            offers: &offers,
            word_columns: language.word_columns,
        };
        let mut memo = FxHashMap::default();
        let mut active = FxHashSet::default();
        let mut out = Vec::with_capacity(split.crossing.len());
        for crossing in &split.crossing {
            let Ok(cross_node) = BoundNodeView::from((bound, binding, crossing.step)).0 else {
                return Box::new([]);
            };
            let collected =
                self.owner
                    .collect_rule_clauses(ctx, cross_node, &mut memo, &mut active);
            if collected.shape.items.is_empty() && collected.words.items.is_empty() {
                return Box::new([]);
            }
            let mut candidate_words: Vec<ClauseSpelling> = collected
                .words
                .items
                .iter()
                .flat_map(|clause| clause.0.iter().cloned())
                .collect();
            candidate_words.sort_unstable();
            candidate_words.dedup();
            let raw = RawRuleRequirements {
                unfiltered: Arc::new(RuleRequirements {
                    unsatisfiable: UnsatisfiableFlag::Satisfiable,
                    shape: collected.shape,
                    words: collected.words,
                    word_origin: collected.word_origin,
                }),
                candidate_words: candidate_words.into_boxed_slice(),
            };
            let req = self.filter_word_clauses(&raw);
            if req.unsatisfiable == UnsatisfiableFlag::Satisfiable
                && req.shape.items.is_empty()
                && req.words.items.is_empty()
            {
                return Box::new([]);
            }
            out.push((*req).clone());
        }
        out.into_boxed_slice()
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments, W: SourceWordsServicePort>
    RuleClauseDeriveServicePort
    for ExactRequirementsReader<'_, ExactService<ExactPolicies<Cat, Op, I>>, W>
{
    fn cached_rule_requirements(
        &self,
        cache: &ScreenRequirements,
        programs: &Programs,
        rule: RuleOrdinal,
        target: ScreenTarget<'_>,
    ) -> CachedRequirementLookup {
        let slot = rule_cache_slot(cache, rule);
        let cell = raw_target_cell(slot, target);
        let mut inserted = InsertionState::Reused;
        let raw = cell.get_or_init(|| {
            inserted = InsertionState::Inserted;
            Arc::new(
                self.owner
                    .derive_raw_rule_requirements(programs, rule, target),
            )
        });
        CachedRequirementLookup {
            requirements: self.filter_word_clauses(raw),
            inserted,
        }
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments, W: SourceWordsServicePort>
    BindingRequirementsServicePort
    for ExactRequirementsReader<'_, ExactService<ExactPolicies<Cat, Op, I>>, W>
{
    /// Derives and caches unbound prerequisite clauses for all admitted bindings.
    fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        let start = self
            .owner
            .policies
            .instruments
            .enter(ScreenPoint::PrepareBindClauses.into());
        let mut entries = Vec::with_capacity(admitted.len());
        let mut insertions = 0_usize;
        for entry in admitted {
            if BoundReadsView::from((bound, entry.binding)).0.is_err() {
                continue;
            }
            let lookup = self.cached_rule_requirements(requirements, programs, entry.rule, target);
            if lookup.inserted == InsertionState::Inserted {
                insertions = insertions.saturating_add(1_usize);
            }
            let crossing_requirements = match BoundCutView::from((bound, entry.binding)).0 {
                Ok(RuleCut::Split(split)) => self.derive_split_crossing_requirements(
                    programs,
                    bound,
                    entry.binding,
                    split,
                    target,
                ),
                Ok(RuleCut::FileLocal | RuleCut::ProjectOnly) | Err(_) => Box::new([]),
            };
            entries.push(DerivedBindingRequirements {
                binding: entry.binding,
                requirements: lookup.requirements,
                crossing_requirements,
            });
        }
        self.owner.policies.instruments.leave(
            start,
            &[MeasurementCount {
                name: ScreenCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(entries.len()).unwrap_or(u64::MAX)),
            }],
        );
        DerivedRequirements {
            entries,
            insertions: Count::from(insertions),
        }
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> ExactRowsServicePort
    for ExactService<ExactPolicies<Cat, Op, I>>
{
    /// Derives an initial [`ExactRowState`] for a direct `BoundSource::Tree` or unique-key
    /// `BoundSource::Catalog` leaf using the source's own input columns (not the consumer's output shape).
    fn source_exact_row(
        &self,
        source: &BoundSource,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Proof<ExactRowState> {
        match source {
            BoundSource::Tree {
                relation,
                form: form @ (TreeForm::Elements | TreeForm::Places | TreeForm::Edges),
                columns,
                ..
            } => self.source_tree_exact_row(*relation, *form, columns, node_domain),
            BoundSource::Catalog { relation, .. } => {
                self.source_catalog_exact_row(*relation, node_domain, program)
            }
            BoundSource::Tree {
                form: TreeForm::TokenLinks,
                ..
            }
            | BoundSource::Node(_)
            | BoundSource::Other => Proof::Unproven,
        }
    }

    /// Propagates exact row provenance across one identity-preserving prepared step.
    fn propagate_exact_row(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        node_domain: DomainId,
        input_rows: &[&ExactRowState],
    ) -> Proof<ExactRowState> {
        if self.identity_preservation(plan, node) != IdentityPreservation::Preserving
            || input_rows.len() != 1_usize
            || PreparedNode::from((plan, node)).sources.len() != 1_usize
        {
            return Proof::Unproven;
        }
        let summary = PreparedNode::from((plan, node)).summary;
        if !matches!(summary.fails, RowFailure::Never) || !summary.tests.is_empty() {
            return Proof::Unproven;
        }
        let Some(single_input) = (match &summary.gate {
            Gate::AllOf(inputs) if inputs.0.len() == 1_usize => inputs.0.first().copied(),
            Gate::AllOf(_) | Gate::AnyOf(_) | Gate::Always => None,
        }) else {
            return Proof::Unproven;
        };
        let Some(&parent_row) = input_rows.get(usize::from(single_input)) else {
            return Proof::Unproven;
        };
        let call = PreparedNode::from((plan, node)).call;
        let op_name = self.policies.operators.name(call);
        let shape_cols = Shape::as_ref(PreparedNode::from((plan, node)).shape);
        let mut cols = ExactColumnsBuf::default();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        for col_idx in 0_usize..shape_cols.len() {
            let Some(origin) = summary.columns.get(col_idx) else {
                return Proof::Unproven;
            };
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == single_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return Proof::Unproven;
                    };
                    let Some(projected) = parent_row.columns.get(idx) else {
                        return Proof::Unproven;
                    };
                    projected.clone()
                }
                ColumnOrigin::Input { .. } | ColumnOrigin::Made => ExactColumn {
                    depth: TreeDepth(0_u8),
                    field: ExactField::Other,
                },
            };
            if exact_col.depth == TreeDepth(0_u8)
                && exact_col.field == ExactField::Location(LocationColumn::Node)
            {
                has_depth0_node = true;
            }
            if exact_col.field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(exact_col);
        }
        let is_project = op_name == OperatorName::Project;
        if is_project && !has_depth0_node && parent_row.guard != NEED_EMPTY {
            return Proof::Unproven;
        }
        let distinct = if is_project && !has_depth0_node {
            Presence::Present
        } else {
            parent_row.distinct
        };
        Proof::Proven(ExactRowState {
            nodes: node_domain,
            guard: parent_row.guard,
            extra_facts: parent_row.extra_facts.clone(),
            columns: cols.into_arc(),
            derivation,
            distinct,
        })
    }
}

impl<Cat, Op, I> ProjectExactServicePort for ExactService<ExactPolicies<Cat, Op, I>> {
    /// Projects exact row columns from a single surviving input side (`kept_input`) through
    /// `node`'s `summary.columns`, rejecting if any `Location` column would come from another input
    /// or if a strict subset projection omits a depth-0 node identity column when required.
    fn project_exact_from_input(
        &self,
        plan: &PreparedProgram,
        spec: ExactProjectionSpec<'_>,
    ) -> Proof<ExactRowState> {
        let ExactProjectionSpec {
            node,
            kept_input,
            parent_row,
            out_domain,
            guard,
            extra_facts,
            require_node_id,
        } = spec;
        let summary = PreparedNode::from((plan, node)).summary;
        let shape_cols = Shape::as_ref(PreparedNode::from((plan, node)).shape);
        let mut cols = ExactColumnsBuf::default();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        let mut all_direct_cols = true;
        for (col_idx, shape_col) in shape_cols.iter().enumerate() {
            let Some(origin) = summary.columns.get(col_idx) else {
                return Proof::Unproven;
            };
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == kept_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return Proof::Unproven;
                    };
                    let Some(projected) = parent_row.columns.get(idx) else {
                        return Proof::Unproven;
                    };
                    projected.clone()
                }
                ColumnOrigin::Input { .. } => {
                    all_direct_cols = false;
                    // Reject if a Location column (File/Node/Span) is taken from a non-kept side.
                    if self.field_from_kind(shape_col.kind) != ExactField::Other {
                        return Proof::Unproven;
                    }
                    ExactColumn {
                        depth: TreeDepth(0_u8),
                        field: ExactField::Other,
                    }
                }
                ColumnOrigin::Made => {
                    all_direct_cols = false;
                    if let Some(constant) =
                        select_made_constant(plan, node, Count::from(col_idx), shape_col.kind)
                    {
                        ExactColumn {
                            depth: TreeDepth(0_u8),
                            field: ExactField::Constant(constant),
                        }
                    } else {
                        ExactColumn {
                            depth: TreeDepth(0_u8),
                            field: ExactField::Other,
                        }
                    }
                }
            };
            if exact_col.depth == TreeDepth(0_u8)
                && exact_col.field == ExactField::Location(LocationColumn::Node)
            {
                has_depth0_node = true;
            }
            if exact_col.field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(exact_col);
        }
        if require_node_id == Presence::Present && !has_depth0_node {
            return Proof::Unproven;
        }
        let is_distinct_select = !has_depth0_node
            && all_direct_cols
            && shape_cols.len() < parent_row.columns.len()
            && matches!(
                SelectCall::from(PreparedNode::from((plan, node)).call),
                SelectCall::Select(_)
            );
        let distinct = if is_distinct_select {
            Presence::Present
        } else {
            parent_row.distinct
        };
        Proof::Proven(ExactRowState {
            nodes: out_domain,
            guard,
            extra_facts,
            columns: cols.into_arc(),
            derivation,
            distinct,
        })
    }

    /// Projects exact row columns across a 2-source `SameNode` inner join where both inputs are
    /// keyed by the same depth-0 node (`input0[col0] == input1[col1]`), preserving columns from
    /// either side (e.g. `edge.parent` at depth 1 alongside `node.(id, file, span)` at depth 0).
    fn project_exact_same_node(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        inputs: [&ExactRowState; 2],
        out_domain: DomainId,
        guard: NeedId,
        extra_facts: Box<[FactSlot]>,
    ) -> Proof<ExactRowState> {
        if inputs[0].distinct == Presence::Present || inputs[1].distinct == Presence::Present {
            return Proof::Unproven;
        }
        let summary = PreparedNode::from((plan, node)).summary;
        let shape_cols = Shape::as_ref(PreparedNode::from((plan, node)).shape);
        let mut cols = ExactColumnsBuf::default();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        for (col_idx, shape_col) in shape_cols.iter().enumerate() {
            let Some(origin) = summary.columns.get(col_idx) else {
                return Proof::Unproven;
            };
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } => {
                    let Some(&parent) = inputs.get(usize::from(input)) else {
                        return Proof::Unproven;
                    };
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return Proof::Unproven;
                    };
                    let Some(projected) = parent.columns.get(idx) else {
                        return Proof::Unproven;
                    };
                    projected.clone()
                }
                ColumnOrigin::Made => {
                    if let Some(constant) =
                        select_made_constant(plan, node, Count::from(col_idx), shape_col.kind)
                    {
                        ExactColumn {
                            depth: TreeDepth(0_u8),
                            field: ExactField::Constant(constant),
                        }
                    } else {
                        ExactColumn {
                            depth: TreeDepth(0_u8),
                            field: ExactField::Other,
                        }
                    }
                }
            };
            if exact_col.depth == TreeDepth(0_u8)
                && exact_col.field == ExactField::Location(LocationColumn::Node)
            {
                has_depth0_node = true;
            }
            if exact_col.field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(exact_col);
        }
        if !has_depth0_node {
            return Proof::Unproven;
        }
        Proof::Proven(ExactRowState {
            nodes: out_domain,
            guard,
            extra_facts,
            columns: cols.into_arc(),
            derivation,
            distinct: Presence::Absent,
        })
    }
}

/// Builds a wildcard-free or last-segment word clause from `literals`.
fn plain_spelled_proof(
    symbols: &FrozenDictionary,
    literals: &[TextId],
    spelling: Spelling,
) -> Proof<RawClause> {
    let mut alts = BTreeSet::new();
    for &word_id in literals {
        let text = TextBytes::from(&symbols[word_id]);
        let bytes: &[u8] = text.into();
        let Ok(raw) = core::str::from_utf8(bytes) else {
            return Proof::Unproven;
        };
        if raw.is_empty() {
            return Proof::Unproven;
        }
        let word = match spelling {
            Spelling::Whole => {
                if is_wildcard_free(text) != Presence::Present {
                    return Proof::Unproven;
                }
                raw
            }
            Spelling::LastSegment(sep) => {
                let sep_char = char::from(sep);
                if is_wildcard_free(text) == Presence::Present {
                    raw.rsplit(sep_char).next().unwrap_or(raw)
                } else if let Some((prefix, last)) = raw.rsplit_once(sep_char)
                    && !last.is_empty()
                    && is_wildcard_free(TextBytes::from(last.as_bytes())) == Presence::Present
                    && !prefix
                        .bytes()
                        .any(|byte| matches!(byte, b'{' | b'}' | b'[' | b']' | b'\\'))
                {
                    last
                } else {
                    return Proof::Unproven;
                }
            }
        };
        if word.is_empty() {
            return Proof::Unproven;
        }
        let _inserted = alts.insert(ClauseSpelling(Box::from(word)));
    }
    if alts.is_empty() {
        Proof::Unproven
    } else {
        Proof::Proven(RawClause(Arc::new(alts)))
    }
}

/// Builds a last-segment word clause from `EndsWith` literals.
fn ends_with_last_segment_proof(
    symbols: &FrozenDictionary,
    literals: &[TextId],
    sep: SegmentSeparator,
) -> Proof<RawClause> {
    let sep_char = char::from(sep);
    let mut alts = BTreeSet::new();
    for &word_id in literals {
        let text = TextBytes::from(&symbols[word_id]);
        let bytes: &[u8] = text.into();
        let Ok(raw) = core::str::from_utf8(bytes) else {
            return Proof::Unproven;
        };
        let Some((_, last)) = raw.rsplit_once(sep_char) else {
            return Proof::Unproven;
        };
        if last.is_empty() {
            return Proof::Unproven;
        }
        let _inserted = alts.insert(ClauseSpelling(Box::from(last)));
    }
    if alts.is_empty() {
        Proof::Unproven
    } else {
        Proof::Proven(RawClause(Arc::new(alts)))
    }
}

impl<Cat, Op, I> WordClausesServicePort for ExactService<ExactPolicies<Cat, Op, I>> {
    /// Builds one word clause from `GlobAny` `literals` using `spelling`, allowing prefix `*`/`?`
    /// wildcards ahead of the final separator for `Spelling::LastSegment` when the last segment is exact.
    fn plain_spelled_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[TextId],
        spelling: Spelling,
    ) -> Proof<RawClause> {
        plain_spelled_proof(symbols, literals, spelling)
    }
    /// Builds one word clause from `EndsWith` `literals` for a `Spelling::LastSegment(sep)` column
    /// when every suffix literal contains `sep` followed by a non-empty last segment.
    fn ends_with_last_segment_clause(
        &self,
        symbols: &FrozenDictionary,
        literals: &[TextId],
        sep: SegmentSeparator,
    ) -> Proof<RawClause> {
        ends_with_last_segment_proof(symbols, literals, sep)
    }
}

/// Maps a projected tree column ordinal to its physical native column ordinal.
fn map_physical_column(columns: &[ColumnNumber], column: ColumnNumber) -> Proof<ColumnNumber> {
    if columns.is_empty() {
        return Proof::Proven(column);
    }
    let Ok(idx) = usize::try_from(u32::from(column)) else {
        return Proof::Unproven;
    };
    columns
        .get(idx)
        .copied()
        .map_or(Proof::Unproven, Proof::Proven)
}

impl<Cat, Op, I> ColumnMappingServicePort for ExactService<ExactPolicies<Cat, Op, I>> {
    /// Maps a projected tree column ordinal to its physical native column ordinal.
    fn physical_column(
        &self,
        columns: &[ColumnNumber],
        column: ColumnNumber,
    ) -> Proof<ColumnNumber> {
        map_physical_column(columns, column)
    }
}

/// Maps a table `CellKind` to its [`ExactField`] when unambiguous.
fn field_from_cell_kind(kind: CellKind) -> ExactField {
    match kind {
        CellKind::File => ExactField::Location(LocationColumn::File),
        CellKind::Node => ExactField::Location(LocationColumn::Node),
        CellKind::Span => ExactField::Location(LocationColumn::Span),
        CellKind::Symbol | CellKind::Number | CellKind::Flag => ExactField::Other,
    }
}

impl<Cat, Op, I> ClassifyFieldServicePort for ExactService<ExactPolicies<Cat, Op, I>> {
    /// Maps a table `CellKind` to its [`ExactField`] when unambiguous.
    fn field_from_kind(&self, kind: CellKind) -> ExactField {
        field_from_cell_kind(kind)
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> ExactServicePort
    for ExactService<ExactPolicies<Cat, Op, I>>
{
    type Requirements<'a, W>
        = ExactRequirementsReader<'a, Self, W>
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;
    /// Finalizes a [`RootCertificate`] if `row` certifies pure depth-zero output columns.
    fn build_certificate(
        &self,
        program: &WitnessProgram,
        root: RootIndex,
        row: &ExactRowState,
    ) -> Proof<RootCertificate> {
        if row.nodes == DOMAIN_ANY || row.derivation != RowDerivation::Pure {
            return Proof::Unproven;
        }
        let mut columns = Vec::with_capacity(row.columns.len());
        let mut locs = Vec::with_capacity(row.columns.len());
        let mut all_locations = true;
        let mut has_file = false;
        let mut has_span = false;
        for col in row.columns.iter() {
            if col.depth != TreeDepth(0_u8) {
                return Proof::Unproven;
            }
            match &col.field {
                ExactField::Location(loc) => {
                    if *loc == LocationColumn::File {
                        has_file = true;
                    } else if *loc == LocationColumn::Span {
                        has_span = true;
                    } else {
                        // Node column requires no extra flag.
                    }
                    locs.push(*loc);
                    columns.push(ExactOutputColumn::Location(*loc));
                }
                ExactField::NodeKind => {
                    all_locations = false;
                    columns.push(ExactOutputColumn::NodeKind);
                }
                ExactField::NodeText => {
                    all_locations = false;
                    columns.push(ExactOutputColumn::NodeText);
                }
                ExactField::Constant(constant) => {
                    all_locations = false;
                    columns.push(ExactOutputColumn::Constant(constant.clone()));
                }
                ExactField::Other => return Proof::Unproven,
            }
        }
        if !has_file || !has_span {
            return Proof::Unproven;
        }
        let mut facts = CertificateFacts::from((program, row.nodes, row.guard)).0;
        facts.extend_from_slice(&row.extra_facts);
        facts.sort_unstable();
        facts.dedup();
        Proof::Proven(RootCertificate {
            root,
            nodes: row.nodes,
            guard: row.guard,
            facts: facts.into_boxed_slice(),
            columns: columns.into_boxed_slice(),
            location_columns: all_locations.then(|| locs.into_boxed_slice()),
            distinct: row.distinct,
        })
    }
}

impl<T> From<Proof<T>> for Option<T> {
    fn from(proof: Proof<T>) -> Self {
        match proof {
            Proof::Proven(value) => Some(value),
            Proof::Unproven => None,
        }
    }
}

/// Builds an offer map from `language.relations` for provenance checks.
fn language_offers(language: &ScreenLanguage<'_>) -> FxHashMap<Relation, TargetOffer> {
    language
        .relations
        .iter()
        .map(|entry| {
            let available = match entry.offered.available {
                Availability::Available => FactAvailability::Available,
                Availability::Unavailable => FactAvailability::Unavailable,
            };
            (
                entry.relation,
                TargetOffer {
                    available,
                    expands: entry.offered.expands,
                    absent: entry.offered.absent,
                },
            )
        })
        .collect()
}

/// Reports `Presence::Present` when `text` contains no glob metacharacters.
fn is_wildcard_free(text: TextBytes<'_>) -> Presence {
    let bytes: &[u8] = text.into();
    if bytes
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'))
    {
        Presence::Absent
    } else {
        Presence::Present
    }
}
