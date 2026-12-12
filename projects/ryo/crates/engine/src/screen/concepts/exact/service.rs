// ignore: idiomatic.arch/file-length - Cohesive exact-certificate derivation, column provenance tracing, and rule clause extraction service.
//! Exact-certificate derivation and catalog-backed column provenance analysis.

use super::types::{
    ColumnProvenance, DomainColumnAlignment, ExactColumn, ExactConstant, ExactField, ExactFlag,
    ExactOutputColumn, LocationColumn, NodeColumnAnchor, RowDerivation, TreeDepth,
};
use crate::screen::concepts::clauses::constants::{FIELD_PREFIX, KIND_PREFIX};
use crate::screen::concepts::clauses::types::{
    CachedRequirementLookup, ClauseBinding, ClauseList, ClauseSpelling, DerivedBindingRequirements,
    DerivedRequirements, InsertionState, RawClause, RuleRequirements, UnsatisfiableFlag,
    WordClauseOrigin,
};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, ExactEligibility, ExactRowState, FactAvailability, FactSlot, NEED_EMPTY,
    NeedId, RootCertificate, RootIndex, TargetOffer, WitnessProgram,
};
use crate::screen::concepts::patterns::service::{
    MAX_VOCAB_PATTERN_MATCHES, PatternCompiler, build_pattern_key, pattern_validity,
    push_plain_glob_bytes, test_pattern,
};
use crate::screen::concepts::patterns::types::{
    CompiledPattern, PatternKey, PatternMatch, PatternText, PatternValidity,
};
use crate::screen::constants::{EMPTY_BYTES, FLAG_FALSE_BYTES, FLAG_TRUE_BYTES};
use crate::screen::types::{
    Availability, ProgramRequirementSlot, ScreenLanguage, ScreenRequirements, ScreenTarget,
    TargetCacheKey,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{SourceWords, Spelling, WordForm};
use ryo_operators::prepare::service::select_arguments;
use ryo_operators::prepare::types::SelectCall;
use ryo_operators::{
    BoundSource, ColumnOrigin, Compare, Function, Gate, InputNumber, OperatorCall, OperatorCatalog,
    OperatorName, PlanConstant, PlanExpression, PlanNodeId, PlanNumber, PreparedProgram,
    RowFailure, RuleOrdinal, SelectedColumns, TreeForm,
};
use ryo_plan::RuleCut;
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{
    Catalog, Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage, TreeReading,
};
use ryo_symbols::{FrozenDictionary, Lookup as _, TextBytes};
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, NameText};
use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};

/// Physical column index of `id` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_ID_COLUMN: u32 = 0_u32;

/// Physical column index of `kind` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_KIND_COLUMN: u32 = 1_u32;

/// Physical column index of `text` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_TEXT_COLUMN: u32 = 2_u32;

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

/// Borrowed immutable inputs for bottom-up rule clause collection.
#[derive(Clone, Copy)]
pub(crate) struct ClauseCollectionInput<'a> {
    /// Prepared rule plan being walked.
    pub plan: &'a PreparedProgram,
    /// Dictionary resolving symbol `TextId`s.
    pub symbols: &'a FrozenDictionary,
    /// Target relation offers controlling own-tree coverage.
    pub offers: &'a FxHashMap<Relation, TargetOffer>,
    /// Language-declared source-word columns.
    pub source_words: SourceWords,
    /// Closed language grammar kind vocabulary.
    pub kinds: &'a [NameText<'static>],
    /// Closed language child-field vocabulary.
    pub fields: &'a [NameText<'static>],
}

/// Shape clause prefix family distinguishing grammar kinds from child fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapePrefix {
    /// Grammar kind term (`k:<kind>`).
    Kind,
    /// Grammar field term (`f:<field>`).
    Field,
}

/// Combined unbound shape and word clauses collected bottom-up for one prepared node.
#[derive(Clone, Debug, Default)]
pub(crate) struct CollectedClauses {
    /// Kind (`k:<kind>`) and field (`f:<field>`) prerequisite clauses.
    pub shape: ClauseList,
    /// Candidate source-word prerequisite clauses prior to identifier filtering.
    pub words: ClauseList,
    /// Provenance of `words` (`FactColumn` if any contributing clause came from a declared fact column).
    pub word_origin: WordClauseOrigin,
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

/// Resolved logical column ordinal and cell kind for one input source column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceColumnInfo {
    /// Logical column ordinal in the input source.
    pub column: ColumnNumber,
    /// Declared cell kind of that column.
    pub kind: CellKind,
}

/// Converts a `Count` column index to [`ColumnNumber`], returning `None` on overflow.
fn col_num_from_index(idx: Count) -> Option<ColumnNumber> {
    match u32::try_from(usize::from(idx)) {
        Ok(val) => Some(ColumnNumber::from(val)),
        Err(_) => None,
    }
}

/// Stack capacity for [`ExactColumnsBuf`] before spilling to a heap `Vec`.
const INLINE_EXACT_COLUMNS: usize = 16_usize;

/// Stack-first accumulator producing `Arc<[ExactColumn]>` in one allocation for schemas up to 16 columns.
struct ExactColumnsBuf {
    /// Inline stack storage covering ordinary catalog and syntax schemas without a temporary `Vec`.
    inline: [ExactColumn; INLINE_EXACT_COLUMNS],
    /// Number of columns written into `inline`.
    inline_len: Count,
    /// Fallback heap vector used only when a schema exceeds 16 columns.
    overflow: Vec<ExactColumn>,
}

impl ExactColumnsBuf {
    /// Creates an empty column buffer.
    fn new() -> Self {
        Self {
            inline: core::array::from_fn(|_| ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Other,
            }),
            inline_len: Count::from(0_usize),
            overflow: Vec::new(),
        }
    }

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
    let SelectCall::Select(select) = select_arguments(plan, node) else {
        return None;
    };
    let SelectedColumns::Items(shared) = &select.columns else {
        return None;
    };
    let item = ryo_operators::operator_catalog::service::items(shared).get(usize::from(col_idx))?;
    exact_constant_from_expr(&item.value, expected_kind)
}

/// Parameters for projecting an input's [`ExactRowState`] across a `Select` or guarded `Antijoin`.
pub(crate) struct ExactProjectionSpec<'a> {
    /// Plan node performing the projection.
    pub node: PlanNodeId,
    /// Surviving input ordinal supplying projected columns.
    pub kept_input: InputNumber,
    /// Upstream exact row state of `kept_input`.
    pub parent_row: &'a ExactRowState,
    /// Output node domain proving exact anchor positions.
    pub out_domain: DomainId,
    /// Guard need that must evaluate empty for the certificate to hold.
    pub guard: NeedId,
    /// Additional catalog fact slots required complete for guarded certification.
    pub extra_facts: Box<[FactSlot]>,
    /// Whether output columns must contain a depth-0 node identity column (`LocationColumn::Node`).
    pub require_node_id: ryo_tree::Presence,
}

/// Sub-service owning the injected `Compare`, `Catalog`, and `OperatorCatalog` collaborators.
#[derive(Debug)]
pub(crate) struct ExactAnalyzer<C, Cat, Op> {
    /// Owned pattern compiler and shared pattern memo.
    patterns: PatternCompiler<C>,
    /// Injected catalog lookup collaborator.
    catalog: Cat,
    /// Injected operator catalog resolving operator names.
    operators: Op,
}

impl<C, Cat, Op> ExactAnalyzer<C, Cat, Op>
where
    C: Compare,
    Cat: Catalog,
    Op: OperatorCatalog,
{
    /// Constructs an exact analyzer owning its `Compare`, `Catalog`, and `OperatorCatalog` collaborators.
    #[must_use = "Store ExactAnalyzer inside WitnessCompiler to query catalog provenance."]
    pub(crate) fn new(compare: C, catalog: Cat, operators: Op) -> Self {
        Self {
            patterns: PatternCompiler::new(compare),
            catalog,
            operators,
        }
    }

    /// Compiles and memoizes `key` through the owned [`PatternCompiler`].
    #[must_use = "Use the compiled pattern to evaluate witnesses or invalidate certificates."]
    pub(crate) fn compile_pattern(&self, key: &PatternKey) -> CompiledPattern {
        self.patterns.compile(key)
    }

    /// Resolves the [`OperatorName`] of `call` via the owned `OperatorCatalog`.
    #[must_use = "Inspect the resolved OperatorName to dispatch exact-row or guard logic."]
    pub(crate) fn operator_name(&self, call: &OperatorCall) -> OperatorName {
        self.operators.name(call)
    }

    /// Derives an initial [`ExactRowState`] for a direct `BoundSource::Tree` leaf.
    fn source_tree_exact_row(
        &self,
        relation: Relation,
        form: TreeForm,
        columns: &[ColumnNumber],
        node_domain: DomainId,
    ) -> Option<ExactRowState> {
        let kinds = self.catalog.kinds(relation);
        let col_count = if columns.is_empty() {
            kinds.len()
        } else {
            columns.len()
        };
        let mut cols = ExactColumnsBuf::new();
        let mut derivation = RowDerivation::Pure;
        for logical_idx in 0_usize..col_count {
            let phys = physical_column(columns, col_num_from_index(Count::from(logical_idx))?)?;
            let Ok(phys_idx) = usize::try_from(u32::from(phys)) else {
                return None;
            };
            let kind = *kinds.get(phys_idx)?;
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
                    (TreeDepth(0_u8), field_from_kind(kind))
                }
                TreeForm::TokenLinks => return None,
            };
            if field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(ExactColumn { depth, field });
        }
        Some(ExactRowState {
            nodes: node_domain,
            guard: NEED_EMPTY,
            extra_facts: Box::new([]),
            columns: cols.into_arc(),
            derivation,
            distinct: ryo_tree::Presence::Absent,
        })
    }

    /// Derives an initial [`ExactRowState`] for a unique-key `BoundSource::Catalog` leaf.
    fn source_catalog_exact_row(
        &self,
        relation: Relation,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Option<ExactRowState> {
        let fact = program
            .facts
            .iter()
            .find(|entry| entry.relation == relation)?;
        if fact.exact != ExactEligibility::Eligible {
            return None;
        }
        let key_col = fact.key_column?;
        let kinds = self.catalog.kinds(relation);
        let mut cols = ExactColumnsBuf::new();
        let mut derivation = RowDerivation::Pure;
        for (idx, &kind) in kinds.iter().enumerate() {
            let col_num = col_num_from_index(Count::from(idx))?;
            let field = match kind {
                CellKind::Node if col_num == key_col => ExactField::Location(LocationColumn::Node),
                CellKind::Node => ExactField::Other,
                other @ (CellKind::Symbol
                | CellKind::File
                | CellKind::Span
                | CellKind::Number
                | CellKind::Flag) => field_from_kind(other),
            };
            if field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(ExactColumn {
                depth: TreeDepth(0_u8),
                field,
            });
        }
        Some(ExactRowState {
            nodes: node_domain,
            guard: NEED_EMPTY,
            extra_facts: Box::new([]),
            columns: cols.into_arc(),
            derivation,
            distinct: ryo_tree::Presence::Absent,
        })
    }

    /// Derives an initial [`ExactRowState`] for a direct `BoundSource::Tree` or unique-key
    /// `BoundSource::Catalog` leaf using the source's own input columns (not the consumer's output shape).
    #[must_use = "Attach the derived source ExactRowState to the leaf NodeWitness."]
    pub(crate) fn source_exact_row(
        &self,
        source: &BoundSource,
        node_domain: DomainId,
        program: &WitnessProgram,
    ) -> Option<ExactRowState> {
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
            | BoundSource::Other => None,
        }
    }

    /// Reports whether `relation` covers the file's own syntax tree under `expands`.
    #[must_use = "Inspect TreeCoverage before attaching exact or source-text witnesses."]
    pub(crate) fn covers_own_tree(&self, relation: Relation, expands: Expansions) -> TreeCoverage {
        self.catalog.covers_own_tree_for(relation, expands)
    }

    /// Returns the tree reading form of `relation`.
    #[must_use = "Inspect TreeReading to classify syntax nodes, edges, or token links."]
    pub(crate) fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.catalog.tree_reading(relation)
    }

    /// Returns the row scope of `relation`.
    #[must_use = "Inspect RowScope to separate file-scoped facts from project-scoped facts."]
    pub(crate) fn scope_of(&self, relation: Relation) -> RowScope {
        self.catalog.scope_of(relation)
    }

    /// Returns the fact form of `relation`.
    #[must_use = "Inspect FactForm to check key columns and filled-relation eligibility."]
    pub(crate) fn fact_form(&self, relation: Relation) -> FactForm {
        self.catalog.fact_form(relation)
    }

    /// Resolves the physical key column ordinal for a keyed filled relation, when present.
    #[must_use = "Store the key column ordinal on WitnessFact for node-domain evaluation."]
    pub(crate) fn key_column_for(
        &self,
        relation: Relation,
        form: FactForm,
    ) -> Option<ColumnNumber> {
        match form {
            FactForm::Filled {
                key: FilledKey::Unique(col) | FilledKey::Many(col),
                ..
            } => {
                let pos = self
                    .catalog
                    .columns(relation)
                    .iter()
                    .position(|&candidate| candidate == col)?;
                match u32::try_from(pos) {
                    Ok(val) => Some(ColumnNumber::from(val)),
                    Err(_) => None,
                }
            }
            FactForm::Filled {
                key: FilledKey::Whole,
                ..
            }
            | FactForm::NodeTable(_) => None,
        }
    }

    /// Resolves a column named `name` on `source`, returning its logical column ordinal and [`CellKind`].
    #[must_use = "Use the resolved SourceColumnInfo for Select condition witness analysis."]
    pub(crate) fn find_source_column(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        name: &ColumnName,
    ) -> Option<SourceColumnInfo> {
        let expected = name.as_ref();
        match source {
            BoundSource::Node(upstream) => {
                let cols = ryo_table::table::service::columns(
                    ryo_operators::prepare::service::shape(plan, *upstream),
                );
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
                let cols = self.catalog.columns(*relation);
                let kinds = self.catalog.kinds(*relation);
                cols.iter().enumerate().find_map(|(idx, &col)| {
                    if <&str>::from(self.catalog.column_name(col)) == expected {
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
                let cols = self.catalog.columns(*relation);
                let kinds = self.catalog.kinds(*relation);
                if columns.is_empty() {
                    cols.iter().enumerate().find_map(|(idx, &col)| {
                        if <&str>::from(self.catalog.column_name(col)) == expected {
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
                        if <&str>::from(self.catalog.column_name(col)) == expected {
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
        }
    }

    /// Reads the cell kind of `column` from `source`'s input shape rather than the consumer's output shape.
    #[must_use = "Use the input column's CellKind to classify path versus text tests."]
    pub(crate) fn input_column_kind(
        &self,
        plan: &PreparedProgram,
        source: &BoundSource,
        column: ColumnNumber,
    ) -> Option<CellKind> {
        let Ok(idx) = usize::try_from(u32::from(column)) else {
            return None;
        };
        match source {
            BoundSource::Node(upstream) => {
                let cols = ryo_table::table::service::columns(
                    ryo_operators::prepare::service::shape(plan, *upstream),
                );
                cols.get(idx).map(|col| col.kind)
            }
            BoundSource::Catalog { relation, .. } => {
                self.catalog.kinds(*relation).get(idx).copied()
            }
            BoundSource::Tree {
                relation, columns, ..
            } => {
                let phys = physical_column(columns, column)?;
                let Ok(phys_idx) = usize::try_from(u32::from(phys)) else {
                    return None;
                };
                self.catalog.kinds(*relation).get(phys_idx).copied()
            }
            BoundSource::Other => None,
        }
    }

    /// Traces `(input, column)` of `node` through `ColumnOrigin` to prove source-text or fact origin.
    #[must_use = "Inspect ColumnProvenance before attaching text or fact witnesses."]
    pub(crate) fn trace_column_provenance(
        &self,
        plan: &PreparedProgram,
        mut node: PlanNodeId,
        mut input: InputNumber,
        mut column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> ColumnProvenance {
        let mut visited = FxHashSet::default();
        while visited.insert((node, input, column)) {
            let sources = ryo_operators::prepare::service::sources(plan, node);
            match sources.get(usize::from(input)) {
                Some(BoundSource::Tree {
                    relation,
                    form: TreeForm::Elements,
                    columns,
                    ..
                }) => {
                    let expands = offers
                        .get(relation)
                        .map_or(Expansions::Included, |item| item.expands);
                    let own_tree = self.catalog.covers_own_tree_for(*relation, expands)
                        == TreeCoverage::OwnTree;
                    if own_tree {
                        match physical_column(columns, column) {
                            Some(phys) if phys == ColumnNumber::from(TREE_KIND_COLUMN) => {
                                return ColumnProvenance::SyntaxKind;
                            }
                            Some(phys) if phys == ColumnNumber::from(TREE_TEXT_COLUMN) => {
                                return ColumnProvenance::SourceText;
                            }
                            Some(_) | None => {}
                        }
                    }
                    return ColumnProvenance::Other;
                }
                Some(BoundSource::Tree {
                    relation,
                    form: TreeForm::Edges,
                    columns,
                    ..
                }) => {
                    let expands = offers
                        .get(relation)
                        .map_or(Expansions::Included, |item| item.expands);
                    let own_tree = self.catalog.covers_own_tree_for(*relation, expands)
                        == TreeCoverage::OwnTree;
                    if own_tree
                        && physical_column(columns, column)
                            == Some(ColumnNumber::from(EDGE_FIELD_COLUMN))
                    {
                        return ColumnProvenance::ChildField;
                    }
                    return ColumnProvenance::Other;
                }
                Some(BoundSource::Catalog { relation, .. }) => {
                    return ColumnProvenance::FactColumn {
                        relation: *relation,
                        column,
                    };
                }
                Some(BoundSource::Node(upstream)) => {
                    let up_summary = ryo_operators::prepare::service::summary(plan, *upstream);
                    let Ok(col_idx) = usize::try_from(u32::from(column)) else {
                        return ColumnProvenance::Other;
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
                        Some(ColumnOrigin::Made) | None => return ColumnProvenance::Other,
                    }
                }
                Some(
                    BoundSource::Tree {
                        form: TreeForm::Places | TreeForm::TokenLinks,
                        ..
                    }
                    | BoundSource::Other,
                )
                | None => return ColumnProvenance::Other,
            }
        }
        ColumnProvenance::Other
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
            let sources = ryo_operators::prepare::service::sources(plan, node);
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
                    let own_tree = self.catalog.covers_own_tree_for(*relation, expands)
                        == TreeCoverage::OwnTree;
                    if !own_tree {
                        return None;
                    }
                    let physical = physical_column(columns, column)?;
                    return Some(TreeColumnOrigin {
                        path,
                        form: *form,
                        physical,
                    });
                }
                Some(BoundSource::Node(upstream)) => {
                    let up_summary = ryo_operators::prepare::service::summary(plan, *upstream);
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

    /// Checks whether `test_column` and `domain_column` (or own-tree `Elements` `anchor_column`) on
    /// `(node, input)` trace along the exact same upstream branch path to the same own-tree row.
    #[must_use = "Verify DomainColumnAlignment before intersecting a tree StepTest domain into gate.domain."]
    pub(crate) fn domain_column_alignment(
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
            if test_origin.form != dom_origin.form || test_origin.path != dom_origin.path {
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

    /// Looks up or computes file requirements for `rule` under `target` using a per-program lock.
    pub(crate) fn cached_rule_requirements(
        &self,
        cache: &ScreenRequirements,
        programs: &Programs,
        rule: RuleOrdinal,
        target: ScreenTarget<'_>,
    ) -> CachedRequirementLookup {
        let slot = {
            let mut guard = cache
                .programs
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            Arc::clone(
                guard
                    .entry(rule)
                    .or_insert_with(|| Arc::new(ProgramRequirementSlot::default())),
            )
        };
        let target_key = match target {
            ScreenTarget::Claimed(lang) => TargetCacheKey::Claimed(lang.language),
            ScreenTarget::Unclaimed => TargetCacheKey::Unclaimed,
        };
        let mut target_guard = slot
            .by_target
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = target_guard.get(&target_key) {
            return CachedRequirementLookup {
                requirements: Arc::clone(existing),
                inserted: InsertionState::Reused,
            };
        }
        let computed = Arc::new(self.derive_rule_requirements(programs, rule, target));
        let _old = target_guard.insert(target_key, Arc::clone(&computed));
        CachedRequirementLookup {
            requirements: computed,
            inserted: InsertionState::Inserted,
        }
    }

    /// Looks up the language-declared source-word [`Spelling`] for a catalog column, when declared.
    fn declared_word_spelling(
        &self,
        relation: Relation,
        column: ColumnNumber,
        source_words: SourceWords,
    ) -> Option<Spelling> {
        let SourceWords::Declared { columns, .. } = source_words else {
            return None;
        };
        if columns.is_empty() {
            return None;
        }
        let Ok(col_idx) = usize::try_from(u32::from(column)) else {
            return None;
        };
        let rel_col = *self.catalog.columns(relation).get(col_idx)?;
        let rel_name = self.catalog.name(relation);
        let col_name = self.catalog.column_name(rel_col);
        columns
            .iter()
            .find(|decl| decl.relation == rel_name && decl.column == col_name)
            .map(|decl| decl.spelling)
    }

    /// Derives conservative unbound content clauses for one loaded rule against `target`.
    fn derive_rule_requirements(
        &self,
        programs: &Programs,
        rule: RuleOrdinal,
        target: ScreenTarget<'_>,
    ) -> RuleRequirements {
        let ScreenTarget::Claimed(language) = target else {
            return RuleRequirements::default();
        };
        let plan = ryo_programs::program_plan(programs, rule);
        let symbols = ryo_programs::symbols(programs);
        let emit = ryo_programs::program_emit(programs, rule);
        let root_node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(0_u32));
        let offers = language_offers(language);
        let collected = self.collect_rule_clauses(
            ClauseCollectionInput {
                plan,
                symbols,
                offers: &offers,
                source_words: language.words,
                kinds: language.kinds,
                fields: language.fields,
            },
            root_node,
            &mut FxHashMap::default(),
            &mut FxHashSet::default(),
        );
        finalize_rule_requirements(collected, language.words)
    }

    /// Evaluates a compiled glob/regex/prefix/suffix predicate against the closed kind or field
    /// vocabulary, returning a prefixed [`RawClause`] when a bounded non-empty proper subset matches.
    fn vocab_pattern_prefixed_clause(
        &self,
        test: &ryo_operators::StepTest,
        ctx: ClauseCollectionInput<'_>,
        tag: ShapePrefix,
    ) -> Option<RawClause> {
        if test.function != Function::GlobAny && test.literals.len() != 1_usize {
            return None;
        }
        let vocab = match tag {
            ShapePrefix::Kind => ctx.kinds,
            ShapePrefix::Field => ctx.fields,
        };
        if vocab.is_empty() {
            return None;
        }
        let key = build_pattern_key(test, ctx.symbols)?;
        let compiled = self.patterns.compile(&key);
        if pattern_validity(&compiled) != PatternValidity::Valid {
            return None;
        }
        if tag == ShapePrefix::Field
            && test_pattern(&compiled, TextBytes::from(EMPTY_BYTES)) != PatternMatch::Misses
        {
            return None;
        }
        let prefix = match tag {
            ShapePrefix::Kind => KIND_PREFIX,
            ShapePrefix::Field => FIELD_PREFIX,
        };
        let mut alts = BTreeSet::new();
        let mut non_empty_vocab = 0_usize;
        for &entry in vocab {
            let spelling: &str = entry.into();
            if spelling.is_empty() {
                continue;
            }
            non_empty_vocab = non_empty_vocab.saturating_add(1_usize);
            match test_pattern(&compiled, TextBytes::from(spelling.as_bytes())) {
                PatternMatch::Matches => {
                    if alts.len() >= MAX_VOCAB_PATTERN_MATCHES {
                        return None;
                    }
                    let mut tagged =
                        String::with_capacity(prefix.len().saturating_add(spelling.len()));
                    tagged.push_str(prefix);
                    tagged.push_str(spelling);
                    let _inserted = alts.insert(ClauseSpelling(tagged.into_boxed_str()));
                }
                PatternMatch::Misses => {}
                PatternMatch::Unknown => return None,
            }
        }
        if alts.is_empty() || (tag == ShapePrefix::Kind && alts.len() >= non_empty_vocab) {
            None
        } else {
            Some(RawClause(Arc::new(alts)))
        }
    }

    /// Collects shape and word clauses from `node`'s static `StepSummary::tests`.
    fn append_step_test_clauses(
        &self,
        ctx: ClauseCollectionInput<'_>,
        node: PlanNodeId,
        tests: &[ryo_operators::StepTest],
        out: &mut CollectedClauses,
    ) {
        for test in tests {
            if test.literals.is_empty() {
                continue;
            }
            if !matches!(
                test.function,
                Function::GlobAny | Function::Matches | Function::StartsWith | Function::EndsWith
            ) {
                continue;
            }
            let provenance =
                self.trace_column_provenance(ctx.plan, node, test.input, test.column, ctx.offers);
            match provenance {
                ColumnProvenance::SyntaxKind => {
                    let clause = if test.function == Function::GlobAny {
                        plain_prefixed_clause(&test.literals, ctx.symbols, ShapePrefix::Kind)
                    } else {
                        None
                    }
                    .or_else(|| self.vocab_pattern_prefixed_clause(test, ctx, ShapePrefix::Kind));
                    if let Some(clause) = clause {
                        out.shape.include(&ClauseList::singleton(clause));
                    }
                }
                ColumnProvenance::ChildField => {
                    let clause = if test.function == Function::GlobAny {
                        plain_prefixed_clause(&test.literals, ctx.symbols, ShapePrefix::Field)
                    } else {
                        None
                    }
                    .or_else(|| self.vocab_pattern_prefixed_clause(test, ctx, ShapePrefix::Field));
                    if let Some(clause) = clause {
                        out.shape.include(&ClauseList::singleton(clause));
                    }
                }
                ColumnProvenance::SourceText if test.function == Function::GlobAny => {
                    if let Some(clause) =
                        plain_spelled_clause(&test.literals, ctx.symbols, Spelling::Whole)
                    {
                        out.words.include(&ClauseList::singleton(clause));
                    }
                }
                ColumnProvenance::FactColumn { relation, column }
                    if test.function == Function::EndsWith =>
                {
                    if let Some(Spelling::LastSegment(sep)) =
                        self.declared_word_spelling(relation, column, ctx.source_words)
                        && let Some(clause) =
                            ends_with_last_segment_clause(&test.literals, ctx.symbols, sep)
                    {
                        out.words.include(&ClauseList::singleton(clause));
                        out.word_origin = WordClauseOrigin::FactColumn;
                    }
                }
                ColumnProvenance::FactColumn { relation, column }
                    if test.function == Function::GlobAny =>
                {
                    if let Some(spelling) =
                        self.declared_word_spelling(relation, column, ctx.source_words)
                        && let Some(clause) =
                            plain_spelled_clause(&test.literals, ctx.symbols, spelling)
                    {
                        out.words.include(&ClauseList::singleton(clause));
                        out.word_origin = WordClauseOrigin::FactColumn;
                    }
                }
                ColumnProvenance::SourceText
                | ColumnProvenance::FactColumn { .. }
                | ColumnProvenance::Other => {}
            }
        }
    }

    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive shape and word clauses.
    pub(crate) fn collect_rule_clauses(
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
        let sources = ryo_operators::prepare::service::sources(ctx.plan, node);
        let summary = ryo_operators::prepare::service::summary(ctx.plan, node);
        let mut out = match &summary.gate {
            Gate::Always => CollectedClauses::default(),
            Gate::AllOf(required) => {
                let mut acc = CollectedClauses::default();
                for &input_num in &required.0 {
                    if let Some(BoundSource::Node(upstream)) = sources.get(usize::from(input_num)) {
                        let sub = self.collect_rule_clauses(ctx, *upstream, memo, active);
                        acc.shape.include(&sub.shape);
                        acc.words.include(&sub.words);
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
                        self.collect_rule_clauses(ctx, *upstream, memo, active)
                    }
                    Some(
                        BoundSource::Tree { .. } | BoundSource::Catalog { .. } | BoundSource::Other,
                    )
                    | None => CollectedClauses::default(),
                };
                for &branch_num in iter {
                    let sub = match sources.get(usize::from(branch_num)) {
                        Some(BoundSource::Node(upstream)) => {
                            self.collect_rule_clauses(ctx, *upstream, memo, active)
                        }
                        Some(
                            BoundSource::Tree { .. }
                            | BoundSource::Catalog { .. }
                            | BoundSource::Other,
                        )
                        | None => CollectedClauses::default(),
                    };
                    acc.shape = acc.shape.either(&sub.shape);
                    acc.words = acc.words.either(&sub.words);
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

    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive literal word clauses.
    #[cfg(test)]
    pub(crate) fn collect_word_clauses(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        symbols: &FrozenDictionary,
        offers: &FxHashMap<Relation, TargetOffer>,
        memo: &mut FxHashMap<PlanNodeId, ClauseList>,
        active: &mut FxHashSet<PlanNodeId>,
    ) -> ClauseList {
        let mut combined_memo = FxHashMap::default();
        let collected = self.collect_rule_clauses(
            ClauseCollectionInput {
                plan,
                symbols,
                offers,
                source_words: SourceWords::Undeclared,
                kinds: &[],
                fields: &[],
            },
            node,
            &mut combined_memo,
            active,
        );
        let _old = memo.insert(node, collected.words.clone());
        collected.words
    }

    /// Derives per-crossing unbound prerequisites for one `RuleCut::Split` binding.
    ///
    /// Returns an empty slice unless `split.crossing` is non-empty AND every single crossing has
    /// at least one file-local shape or word clause (or is unsatisfiable).
    fn derive_split_crossing_requirements(
        &self,
        programs: &Programs,
        bound: &BoundPrograms,
        binding: ryo_plan::BindingNumber,
        split: &ryo_plan::Cut,
        target: ScreenTarget<'_>,
    ) -> Box<[RuleRequirements]> {
        let ScreenTarget::Claimed(language) = target else {
            return Box::new([]);
        };
        if split.crossing.is_empty() {
            return Box::new([]);
        }
        let plan = ryo_programs::bound_plan(bound);
        let symbols = ryo_programs::symbols(programs);
        let offers = language_offers(language);
        let ctx = ClauseCollectionInput {
            plan,
            symbols,
            offers: &offers,
            source_words: language.words,
            kinds: language.kinds,
            fields: language.fields,
        };
        let mut memo = FxHashMap::default();
        let mut active = FxHashSet::default();
        let mut out = Vec::with_capacity(split.crossing.len());
        for crossing in &split.crossing {
            let cross_node = ryo_programs::node(bound, binding, crossing.step);
            let collected = self.collect_rule_clauses(ctx, cross_node, &mut memo, &mut active);
            let req = finalize_rule_requirements(collected, language.words);
            if req.unsatisfiable == UnsatisfiableFlag::Satisfiable
                && req.shape.items.is_empty()
                && req.words.items.is_empty()
            {
                return Box::new([]);
            }
            out.push(req);
        }
        out.into_boxed_slice()
    }

    /// Derives and caches unbound prerequisite clauses for all admitted bindings.
    #[must_use = "Pass the derived requirements into bind_clause_atoms to intern clause atoms."]
    pub(crate) fn derive_binding_requirements(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[ClauseBinding],
        target: ScreenTarget<'_>,
    ) -> DerivedRequirements {
        let mut entries = Vec::with_capacity(admitted.len());
        let mut insertions = 0_usize;
        for entry in admitted {
            if ryo_programs::reads(bound, entry.binding).is_err() {
                continue;
            }
            let lookup = self.cached_rule_requirements(requirements, programs, entry.rule, target);
            if lookup.inserted == InsertionState::Inserted {
                insertions = insertions.saturating_add(1_usize);
            }
            let crossing_requirements = match ryo_programs::bound_cut(bound, entry.binding) {
                RuleCut::Split(split) => self.derive_split_crossing_requirements(
                    programs,
                    bound,
                    entry.binding,
                    split,
                    target,
                ),
                RuleCut::FileLocal | RuleCut::ProjectOnly => Box::new([]),
            };
            entries.push(DerivedBindingRequirements {
                binding: entry.binding,
                requirements: lookup.requirements,
                crossing_requirements,
            });
        }
        DerivedRequirements {
            entries,
            insertions: Count::from(insertions),
        }
    }
    /// Classifies whether `node` is a single-input identity-preserving step allowed to propagate exact rows.
    fn identity_preservation(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
    ) -> IdentityPreservation {
        let call = ryo_operators::prepare::service::call(plan, node);
        match self.operators.name(call) {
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

    /// Propagates exact row provenance across one identity-preserving prepared step.
    #[must_use = "Store the propagated exact row when the step preserves exact node identity."]
    pub(crate) fn propagate_exact_row(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        node_domain: DomainId,
        input_rows: &[Option<&ExactRowState>],
    ) -> Option<ExactRowState> {
        if self.identity_preservation(plan, node) != IdentityPreservation::Preserving
            || input_rows.len() != 1_usize
            || ryo_operators::prepare::service::sources(plan, node).len() != 1_usize
        {
            return None;
        }
        let summary = ryo_operators::prepare::service::summary(plan, node);
        if !matches!(summary.fails, RowFailure::Never) || !summary.tests.is_empty() {
            return None;
        }
        let single_input = match &summary.gate {
            Gate::AllOf(inputs) if inputs.0.len() == 1_usize => inputs.0.first().copied(),
            Gate::AllOf(_) | Gate::AnyOf(_) | Gate::Always => None,
        }?;
        let parent_row = (*input_rows.get(usize::from(single_input))?)?;
        let call = ryo_operators::prepare::service::call(plan, node);
        let op_name = self.operators.name(call);
        let shape_cols =
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(plan, node));
        let mut cols = ExactColumnsBuf::new();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        for (col_idx, _) in shape_cols.iter().enumerate() {
            let origin = summary.columns.get(col_idx)?;
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == single_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return None;
                    };
                    parent_row.columns.get(idx)?.clone()
                }
                ColumnOrigin::Made | ColumnOrigin::Input { .. } => ExactColumn {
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
            return None;
        }
        let distinct = if is_project && !has_depth0_node {
            ryo_tree::Presence::Present
        } else {
            parent_row.distinct
        };
        Some(ExactRowState {
            nodes: node_domain,
            guard: parent_row.guard,
            extra_facts: parent_row.extra_facts.clone(),
            columns: cols.into_arc(),
            derivation,
            distinct,
        })
    }

    /// Projects exact row columns from a single surviving input side (`kept_input`) through
    /// `node`'s `summary.columns`, rejecting if any `Location` column would come from another input
    /// or if a strict subset projection omits a depth-0 node identity column when required.
    #[must_use = "Store the projected ExactRowState when Select or Antijoin preserves exact node identity."]
    pub(crate) fn project_exact_from_input(
        plan: &PreparedProgram,
        spec: ExactProjectionSpec<'_>,
    ) -> Option<ExactRowState> {
        let ExactProjectionSpec {
            node,
            kept_input,
            parent_row,
            out_domain,
            guard,
            extra_facts,
            require_node_id,
        } = spec;
        let summary = ryo_operators::prepare::service::summary(plan, node);
        let shape_cols =
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(plan, node));
        let mut cols = ExactColumnsBuf::new();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        let mut all_direct_cols = true;
        for (col_idx, shape_col) in shape_cols.iter().enumerate() {
            let origin = summary.columns.get(col_idx)?;
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == kept_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return None;
                    };
                    parent_row.columns.get(idx)?.clone()
                }
                ColumnOrigin::Input { .. } => {
                    all_direct_cols = false;
                    // Reject if a Location column (File/Node/Span) is taken from a non-kept side.
                    if field_from_kind(shape_col.kind) != ExactField::Other {
                        return None;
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
        if require_node_id == ryo_tree::Presence::Present && !has_depth0_node {
            return None;
        }
        let is_distinct_select = !has_depth0_node
            && all_direct_cols
            && shape_cols.len() < parent_row.columns.len()
            && matches!(select_arguments(plan, node), SelectCall::Select(_));
        let distinct = if is_distinct_select {
            ryo_tree::Presence::Present
        } else {
            parent_row.distinct
        };
        Some(ExactRowState {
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
    #[must_use = "Store the projected ExactRowState when a SameNode join preserves exact node identity."]
    pub(crate) fn project_exact_same_node(
        plan: &PreparedProgram,
        node: PlanNodeId,
        inputs: [&ExactRowState; 2],
        out_domain: DomainId,
        guard: NeedId,
        extra_facts: Box<[FactSlot]>,
    ) -> Option<ExactRowState> {
        if inputs[0].distinct == ryo_tree::Presence::Present
            || inputs[1].distinct == ryo_tree::Presence::Present
        {
            return None;
        }
        let summary = ryo_operators::prepare::service::summary(plan, node);
        let shape_cols =
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(plan, node));
        let mut cols = ExactColumnsBuf::new();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        for (col_idx, shape_col) in shape_cols.iter().enumerate() {
            let origin = summary.columns.get(col_idx)?;
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } => {
                    let parent = *inputs.get(usize::from(input))?;
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return None;
                    };
                    parent.columns.get(idx)?.clone()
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
            return None;
        }
        Some(ExactRowState {
            nodes: out_domain,
            guard,
            extra_facts,
            columns: cols.into_arc(),
            derivation,
            distinct: ryo_tree::Presence::Absent,
        })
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

/// Filters candidate word clauses through the language identifier classifier and packages them
/// into a [`RuleRequirements`] record.
fn finalize_rule_requirements(
    collected: CollectedClauses,
    source_words: SourceWords,
) -> RuleRequirements {
    if collected.shape.items.is_empty() && collected.words.items.is_empty() {
        return RuleRequirements::default();
    }
    let mut kept_words = ClauseList::default();
    if !collected.words.items.is_empty()
        && let SourceWords::Declared { identifier, .. } = source_words
    {
        let all_spellings: Vec<ClauseSpelling> = collected
            .words
            .items
            .iter()
            .flat_map(|clause| clause.0.iter().cloned())
            .collect();
        let candidates: Vec<NameText<'_>> = all_spellings
            .iter()
            .map(|word| NameText::from(word.0.as_ref()))
            .collect();
        let mut forms = vec![WordForm::NotIdentifier; candidates.len()];
        identifier.classify(&candidates, &mut forms);
        let allowed: FxHashSet<ClauseSpelling> = all_spellings
            .into_iter()
            .zip(forms)
            .filter_map(|(word, form)| (form == WordForm::Identifier).then_some(word))
            .collect();
        for clause in collected.words.items {
            if clause.0.iter().all(|word| allowed.contains(word)) {
                kept_words.push_clause(clause);
            }
        }
    }
    RuleRequirements {
        unsatisfiable: UnsatisfiableFlag::Satisfiable,
        shape: collected.shape,
        words: kept_words,
        word_origin: collected.word_origin,
    }
}

/// Builds one prefixed shape clause (`k:<kind>` or `f:<field>`) from plain or brace-alternated
/// `GlobAny` `literals`.
fn plain_prefixed_clause(
    literals: &[ryo_symbols::TextId],
    symbols: &FrozenDictionary,
    tag: ShapePrefix,
) -> Option<RawClause> {
    let prefix = match tag {
        ShapePrefix::Kind => KIND_PREFIX,
        ShapePrefix::Field => FIELD_PREFIX,
    };
    let mut alts = BTreeSet::new();
    let mut expanded = Vec::with_capacity(literals.len());
    for &word_id in literals {
        expanded.clear();
        if push_plain_glob_bytes(symbols.text(word_id), &mut expanded) == ryo_tree::Presence::Absent
        {
            return None;
        }
        for spelling in &expanded {
            if spelling.0.is_empty() {
                return None;
            }
            let mut tagged = String::with_capacity(prefix.len().saturating_add(spelling.0.len()));
            tagged.push_str(prefix);
            tagged.push_str(spelling.0.as_ref());
            let _inserted = alts.insert(ClauseSpelling(tagged.into_boxed_str()));
        }
    }
    if alts.is_empty() {
        None
    } else {
        Some(RawClause(Arc::new(alts)))
    }
}

/// Builds one word clause from `GlobAny` `literals` using `spelling`, expanding single brace
/// alternations `{a,b}` and allowing prefix `*`/`?` wildcards ahead of the final separator for
/// `Spelling::LastSegment` when the last segment expands to exact non-empty words.
pub(super) fn plain_spelled_clause(
    literals: &[ryo_symbols::TextId],
    symbols: &FrozenDictionary,
    spelling: Spelling,
) -> Option<RawClause> {
    let mut alts = BTreeSet::new();
    let mut expanded = Vec::with_capacity(literals.len());
    for &word_id in literals {
        let text = symbols.text(word_id);
        expanded.clear();
        if push_plain_glob_bytes(text, &mut expanded) == ryo_tree::Presence::Present {
            for item in &expanded {
                if item.0.is_empty() {
                    return None;
                }
                let word = match spelling {
                    Spelling::Whole => item.0.as_ref(),
                    Spelling::LastSegment(sep) => {
                        let sep_char = char::from(sep);
                        item.0.rsplit(sep_char).next().unwrap_or(item.0.as_ref())
                    }
                };
                if word.is_empty() {
                    return None;
                }
                let _inserted = alts.insert(ClauseSpelling(Box::from(word)));
            }
            continue;
        }
        let Spelling::LastSegment(sep) = spelling else {
            return None;
        };
        let sep_char = char::from(sep);
        let bytes: &[u8] = text.into();
        let Ok(raw) = core::str::from_utf8(bytes) else {
            return None;
        };
        let (prefix, last) = raw.rsplit_once(sep_char)?;
        if last.is_empty()
            || prefix
                .bytes()
                .any(|byte| matches!(byte, b'{' | b'}' | b'[' | b']' | b'\\'))
        {
            return None;
        }
        expanded.clear();
        if push_plain_glob_bytes(TextBytes::from(last.as_bytes()), &mut expanded)
            == ryo_tree::Presence::Absent
        {
            return None;
        }
        for item in expanded.drain(..) {
            if item.0.is_empty() || item.0.contains(sep_char) {
                return None;
            }
            let _inserted = alts.insert(ClauseSpelling(item.0));
        }
    }
    if alts.is_empty() {
        None
    } else {
        Some(RawClause(Arc::new(alts)))
    }
}

/// Builds one word clause from `EndsWith` `literals` for a `Spelling::LastSegment(sep)` column
/// when every suffix literal contains `sep` followed by a non-empty last segment.
pub(super) fn ends_with_last_segment_clause(
    literals: &[ryo_symbols::TextId],
    symbols: &FrozenDictionary,
    sep: ryo_language::SegmentSeparator,
) -> Option<RawClause> {
    let sep_char = char::from(sep);
    let mut alts = BTreeSet::new();
    for &word_id in literals {
        let text = symbols.text(word_id);
        let bytes: &[u8] = text.into();
        let Ok(raw) = core::str::from_utf8(bytes) else {
            return None;
        };
        let (_, last) = raw.rsplit_once(sep_char)?;
        if last.is_empty() {
            return None;
        }
        let _inserted = alts.insert(ClauseSpelling(Box::from(last)));
    }
    if alts.is_empty() {
        None
    } else {
        Some(RawClause(Arc::new(alts)))
    }
}

/// Maps a projected tree column ordinal to its physical native column ordinal.
#[must_use = "Use the physical column ordinal to check native tree column identity."]
pub(crate) fn physical_column(
    columns: &[ColumnNumber],
    column: ColumnNumber,
) -> Option<ColumnNumber> {
    if columns.is_empty() {
        return Some(column);
    }
    let Ok(idx) = usize::try_from(u32::from(column)) else {
        return None;
    };
    columns.get(idx).copied()
}

/// Maps a table `CellKind` to its [`ExactField`] when unambiguous.
#[must_use = "Inspect the ExactField to classify an output column for exact certification."]
pub(crate) fn field_from_kind(kind: CellKind) -> ExactField {
    match kind {
        CellKind::File => ExactField::Location(LocationColumn::File),
        CellKind::Node => ExactField::Location(LocationColumn::Node),
        CellKind::Span => ExactField::Location(LocationColumn::Span),
        CellKind::Symbol | CellKind::Number | CellKind::Flag => ExactField::Other,
    }
}

/// Finalizes a [`RootCertificate`] if `row` certifies pure depth-zero output columns.
#[must_use = "Attach the RootCertificate to WitnessProgram::exact when proved."]
pub(crate) fn build_certificate(
    program: &WitnessProgram,
    root: RootIndex,
    row: &ExactRowState,
) -> Option<RootCertificate> {
    if row.nodes == DOMAIN_ANY || row.derivation != RowDerivation::Pure {
        return None;
    }
    let mut columns = Vec::with_capacity(row.columns.len());
    let mut locs = Vec::with_capacity(row.columns.len());
    let mut all_locations = true;
    let mut has_file = false;
    let mut has_span = false;
    for col in row.columns.iter() {
        if col.depth != TreeDepth(0_u8) {
            return None;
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
            ExactField::Other => return None,
        }
    }
    if !has_file || !has_span {
        return None;
    }
    let mut facts: Vec<FactSlot> = Vec::new();
    program.collect_fact_slots(row.nodes, &mut facts);
    program.collect_need_fact_slots(row.guard, &mut facts);
    facts.extend_from_slice(&row.extra_facts);
    facts.sort_unstable();
    facts.dedup();
    Some(RootCertificate {
        root,
        nodes: row.nodes,
        guard: row.guard,
        facts: facts.into_boxed_slice(),
        columns: columns.into_boxed_slice(),
        location_columns: all_locations.then(|| locs.into_boxed_slice()),
        distinct: row.distinct,
    })
}
