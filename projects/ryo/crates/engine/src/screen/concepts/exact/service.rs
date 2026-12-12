// ignore: idiomatic.arch/file-length - Cohesive exact-certificate derivation, column provenance tracing, and rule clause extraction service.
//! Exact-certificate derivation and catalog-backed column provenance analysis.

use super::types::{
    ColumnProvenance, DomainColumnAlignment, ExactColumn, ExactField, LocationColumn,
    RowDerivation, TreeDepth,
};
use crate::screen::concepts::clauses::constants::{FIELD_PREFIX, KIND_PREFIX};
use crate::screen::concepts::clauses::service::{is_wildcard_free, language_offers};
use crate::screen::concepts::clauses::types::{
    CachedRequirementLookup, ClauseBinding, ClauseList, ClauseSpelling, DerivedBindingRequirements,
    DerivedRequirements, InsertionState, RawClause, RuleRequirements, UnsatisfiableFlag,
    WordClauseOrigin,
};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, ExactEligibility, ExactRowState, FactSlot, NEED_EMPTY, NeedId,
    RootCertificate, RootIndex, TargetOffer, WitnessProgram,
};
use crate::screen::types::{
    ProgramRequirementSlot, ScreenCount, ScreenPoint, ScreenRequirements, ScreenTarget,
    TargetCacheKey,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{SourceWords, Spelling, WordForm};
use ryo_operators::{
    BoundSource, ColumnOrigin, Function, Gate, InputNumber, OperatorCatalog, OperatorName,
    PlanNodeId, PreparedProgram, RowFailure, RuleOrdinal, TreeForm,
};
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{
    Catalog, Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage, TreeReading,
};
use ryo_symbols::{FrozenDictionary, Lookup as _};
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
            inline: [ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Other,
            }; INLINE_EXACT_COLUMNS],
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
            let slice = self
                .inline
                .get(..usize::from(self.inline_len))
                .unwrap_or(&[]);
            Arc::from(slice)
        } else {
            Arc::from(self.overflow)
        }
    }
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

/// Sub-service owning the injected `Catalog` and `OperatorCatalog` collaborators for provenance and relation queries.
#[derive(Debug)]
pub(crate) struct ExactAnalyzer<Cat, Op, I> {
    /// Recorder for clause binding.
    instruments: I,
    /// Injected catalog lookup collaborator.
    catalog: Cat,
    /// Injected operator catalog resolving operator names.
    operators: Op,
}

impl<Cat, Op, I> ExactAnalyzer<Cat, Op, I>
where
    I: Instruments,
    Cat: Catalog,
    Op: OperatorCatalog,
{
    /// Constructs an exact analyzer owning its `Catalog` and `OperatorCatalog` collaborators.
    #[must_use = "Store ExactAnalyzer inside WitnessCompiler to query catalog provenance."]
    pub(crate) const fn new(catalog: Cat, operators: Op, instruments: I) -> Self {
        Self {
            instruments,
            catalog,
            operators,
        }
    }

    /// Resolves the [`OperatorName`] of `call` via the owned `OperatorCatalog`.
    #[must_use = "Inspect the resolved OperatorName to dispatch exact-row or guard logic."]
    pub(crate) fn operator_name(&self, call: &ryo_operators::OperatorCall) -> OperatorName {
        self.operators.name(call)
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
            } => {
                let kinds = self.catalog.kinds(*relation);
                let col_count = if columns.is_empty() {
                    kinds.len()
                } else {
                    columns.len()
                };
                let mut cols = ExactColumnsBuf::new();
                let mut derivation = RowDerivation::Pure;
                for logical_idx in 0_usize..col_count {
                    let phys =
                        physical_column(columns, col_num_from_index(Count::from(logical_idx))?)?;
                    let Ok(phys_idx) = usize::try_from(u32::from(phys)) else {
                        return None;
                    };
                    let kind = *kinds.get(phys_idx)?;
                    let (depth, field) = match form {
                        TreeForm::Elements if u32::from(phys) == TREE_ID_COLUMN => {
                            (TreeDepth(0_u8), ExactField::Location(LocationColumn::Node))
                        }
                        TreeForm::Elements | TreeForm::Places => {
                            (TreeDepth(0_u8), field_from_kind(kind))
                        }
                        TreeForm::Edges if u32::from(phys) == EDGE_PARENT_COLUMN => {
                            (TreeDepth(1_u8), ExactField::Location(LocationColumn::Node))
                        }
                        TreeForm::Edges if u32::from(phys) == EDGE_CHILD_COLUMN => {
                            (TreeDepth(0_u8), ExactField::Location(LocationColumn::Node))
                        }
                        TreeForm::Edges => (TreeDepth(0_u8), field_from_kind(kind)),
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
                })
            }
            BoundSource::Catalog { relation, .. } => {
                let fact = program
                    .facts
                    .iter()
                    .find(|entry| entry.relation == *relation)?;
                if fact.exact != ExactEligibility::Eligible {
                    return None;
                }
                let key_col = fact.key_column?;
                let kinds = self.catalog.kinds(*relation);
                let mut cols = ExactColumnsBuf::new();
                let mut derivation = RowDerivation::Pure;
                for (idx, &kind) in kinds.iter().enumerate() {
                    let col_num = col_num_from_index(Count::from(idx))?;
                    let field = match kind {
                        CellKind::Node if col_num == key_col => {
                            ExactField::Location(LocationColumn::Node)
                        }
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
                })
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

    /// Checks whether `test_column` and `domain_column` on `(node, input)` trace along the exact
    /// same upstream branch path to the same own-tree node or edge row.
    #[must_use = "Verify DomainColumnAlignment before intersecting a tree StepTest domain into gate.domain."]
    pub(crate) fn domain_column_alignment(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        test_column: ColumnNumber,
        domain_column: Option<ColumnNumber>,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> DomainColumnAlignment {
        let Some(dom_col) = domain_column else {
            return DomainColumnAlignment::Different;
        };
        let Some(test_origin) =
            self.trace_tree_column_origin(plan, node, input, test_column, offers)
        else {
            return DomainColumnAlignment::Different;
        };
        let Some(dom_origin) = self.trace_tree_column_origin(plan, node, input, dom_col, offers)
        else {
            return DomainColumnAlignment::Different;
        };
        if test_origin.form != dom_origin.form || test_origin.path != dom_origin.path {
            return DomainColumnAlignment::Different;
        }
        match test_origin.form {
            TreeForm::Elements if dom_origin.physical == ColumnNumber::from(TREE_ID_COLUMN) => {
                DomainColumnAlignment::SameNode
            }
            TreeForm::Edges if dom_origin.physical == ColumnNumber::from(EDGE_CHILD_COLUMN) => {
                DomainColumnAlignment::SameNode
            }
            TreeForm::Edges if dom_origin.physical == ColumnNumber::from(EDGE_PARENT_COLUMN) => {
                DomainColumnAlignment::EdgeParent
            }
            TreeForm::Elements | TreeForm::Edges | TreeForm::Places | TreeForm::TokenLinks => {
                DomainColumnAlignment::Different
            }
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
            },
            root_node,
            &mut FxHashMap::default(),
            &mut FxHashSet::default(),
        );
        if collected.shape.items.is_empty() && collected.words.items.is_empty() {
            return RuleRequirements::default();
        }
        let mut kept_words = ClauseList::default();
        if !collected.words.items.is_empty()
            && let SourceWords::Declared { identifier, .. } = language.words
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
            if test.function == Function::EndsWith {
                let provenance = self.trace_column_provenance(
                    ctx.plan,
                    node,
                    test.input,
                    test.column,
                    ctx.offers,
                );
                if let ColumnProvenance::FactColumn { relation, column } = provenance
                    && let Some(Spelling::LastSegment(sep)) =
                        self.declared_word_spelling(relation, column, ctx.source_words)
                    && let Some(clause) =
                        ends_with_last_segment_clause(&test.literals, ctx.symbols, sep)
                {
                    out.words.include(&ClauseList::singleton(clause));
                    out.word_origin = WordClauseOrigin::FactColumn;
                }
                continue;
            }
            if test.function != Function::GlobAny {
                continue;
            }
            let provenance =
                self.trace_column_provenance(ctx.plan, node, test.input, test.column, ctx.offers);
            match provenance {
                ColumnProvenance::SyntaxKind => {
                    if let Some(clause) =
                        plain_prefixed_clause(&test.literals, ctx.symbols, ShapePrefix::Kind)
                    {
                        out.shape.include(&ClauseList::singleton(clause));
                    }
                }
                ColumnProvenance::ChildField => {
                    if let Some(clause) =
                        plain_prefixed_clause(&test.literals, ctx.symbols, ShapePrefix::Field)
                    {
                        out.shape.include(&ClauseList::singleton(clause));
                    }
                }
                ColumnProvenance::SourceText => {
                    if let Some(clause) =
                        plain_spelled_clause(&test.literals, ctx.symbols, Spelling::Whole)
                    {
                        out.words.include(&ClauseList::singleton(clause));
                    }
                }
                ColumnProvenance::FactColumn { relation, column } => {
                    if let Some(spelling) =
                        self.declared_word_spelling(relation, column, ctx.source_words)
                        && let Some(clause) =
                            plain_spelled_clause(&test.literals, ctx.symbols, spelling)
                    {
                        out.words.include(&ClauseList::singleton(clause));
                        out.word_origin = WordClauseOrigin::FactColumn;
                    }
                }
                ColumnProvenance::Other => {}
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
            },
            node,
            &mut combined_memo,
            active,
        );
        let _old = memo.insert(node, collected.words.clone());
        collected.words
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
        let start = self
            .instruments
            .enter(ScreenPoint::PrepareBindClauses.into());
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
            entries.push(DerivedBindingRequirements {
                binding: entry.binding,
                requirements: lookup.requirements,
            });
        }
        self.instruments.leave(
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
        let shape_cols =
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(plan, node));
        let mut cols = ExactColumnsBuf::new();
        let mut derivation = RowDerivation::Pure;
        for col_idx in 0_usize..shape_cols.len() {
            let origin = summary.columns.get(col_idx)?;
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == single_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return None;
                    };
                    *parent_row.columns.get(idx)?
                }
                ColumnOrigin::Input { .. } | ColumnOrigin::Made => ExactColumn {
                    depth: TreeDepth(0_u8),
                    field: ExactField::Other,
                },
            };
            if exact_col.field == ExactField::Other {
                derivation = RowDerivation::HasDerived;
            }
            cols.push(exact_col);
        }
        Some(ExactRowState {
            nodes: node_domain,
            guard: parent_row.guard,
            extra_facts: parent_row.extra_facts.clone(),
            columns: cols.into_arc(),
            derivation,
        })
    }

    /// Projects exact row columns from a single surviving input side (`kept_input`) through
    /// `node`'s `summary.columns`, rejecting if any `Location` column would come from another input
    /// or if a strict subset projection omits a depth-0 node identity column.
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
        for (col_idx, shape_col) in shape_cols.iter().enumerate() {
            let origin = summary.columns.get(col_idx)?;
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == kept_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return None;
                    };
                    *parent_row.columns.get(idx)?
                }
                ColumnOrigin::Input { .. } => {
                    // Reject if a Location column (File/Node/Span) is taken from a non-kept side.
                    if field_from_kind(shape_col.kind) != ExactField::Other {
                        return None;
                    }
                    ExactColumn {
                        depth: TreeDepth(0_u8),
                        field: ExactField::Other,
                    }
                }
                ColumnOrigin::Made => ExactColumn {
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
        if require_node_id == ryo_tree::Presence::Present && !has_depth0_node {
            return None;
        }
        Some(ExactRowState {
            nodes: out_domain,
            guard,
            extra_facts,
            columns: cols.into_arc(),
            derivation,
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
        let summary = ryo_operators::prepare::service::summary(plan, node);
        let shape_cols =
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(plan, node));
        let mut cols = ExactColumnsBuf::new();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        for col_idx in 0_usize..shape_cols.len() {
            let origin = summary.columns.get(col_idx)?;
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } => {
                    let parent = *inputs.get(usize::from(input))?;
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return None;
                    };
                    *parent.columns.get(idx)?
                }
                ColumnOrigin::Made => ExactColumn {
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
        if !has_depth0_node {
            return None;
        }
        Some(ExactRowState {
            nodes: out_domain,
            guard,
            extra_facts,
            columns: cols.into_arc(),
            derivation,
        })
    }
}

/// Builds one wildcard-free prefixed shape clause (`k:<kind>` or `f:<field>`) from `literals`.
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
    for &word_id in literals {
        let text = symbols.text(word_id);
        let bytes: &[u8] = text.into();
        let Ok(spelling) = core::str::from_utf8(bytes) else {
            return None;
        };
        if spelling.is_empty() || is_wildcard_free(text) != ryo_tree::Presence::Present {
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

/// Builds one word clause from `GlobAny` `literals` using `spelling`, allowing prefix `*`/`?`
/// wildcards ahead of the final separator for `Spelling::LastSegment` when the last segment is exact.
pub(super) fn plain_spelled_clause(
    literals: &[ryo_symbols::TextId],
    symbols: &FrozenDictionary,
    spelling: Spelling,
) -> Option<RawClause> {
    let mut alts = BTreeSet::new();
    for &word_id in literals {
        let text = symbols.text(word_id);
        let bytes: &[u8] = text.into();
        let Ok(raw) = core::str::from_utf8(bytes) else {
            return None;
        };
        if raw.is_empty() {
            return None;
        }
        let word = match spelling {
            Spelling::Whole => {
                if is_wildcard_free(text) != ryo_tree::Presence::Present {
                    return None;
                }
                raw
            }
            Spelling::LastSegment(sep) => {
                let sep_char = char::from(sep);
                if is_wildcard_free(text) == ryo_tree::Presence::Present {
                    raw.rsplit(sep_char).next().unwrap_or(raw)
                } else if let Some((prefix, last)) = raw.rsplit_once(sep_char)
                    && !last.is_empty()
                    && is_wildcard_free(ryo_symbols::TextBytes::from(last.as_bytes()))
                        == ryo_tree::Presence::Present
                    && !prefix
                        .bytes()
                        .any(|byte| matches!(byte, b'{' | b'}' | b'[' | b']' | b'\\'))
                {
                    last
                } else {
                    return None;
                }
            }
        };
        if word.is_empty() {
            return None;
        }
        let _inserted = alts.insert(ClauseSpelling(Box::from(word)));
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

/// Finalizes a [`RootCertificate`] if `row` certifies pure depth-zero location columns.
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
    let mut has_file = false;
    let mut has_span = false;
    for col in row.columns.iter() {
        if col.depth != TreeDepth(0_u8) {
            return None;
        }
        match col.field {
            ExactField::Location(loc) => {
                if loc == LocationColumn::File {
                    has_file = true;
                } else if loc == LocationColumn::Span {
                    has_span = true;
                } else {
                    // Node column requires no extra flag.
                }
                columns.push(loc);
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
    })
}
