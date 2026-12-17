// ignore: idiomatic.arch/file-length - Cohesive exact-certificate derivation, column provenance tracing, and rule clause extraction service.
//! Exact-certificate derivation and catalog-backed column provenance analysis.
use super::constants::INLINE_EXACT_COLUMNS;
use super::interface::{
    BindingRequirementsServicePort, ColumnAnalysisServicePort, ExactRowsServicePort,
    ExactServicePort, ProjectExactServicePort, RelationFactsServicePort, SourceMetadataServicePort,
};
use super::types::ExactColumnsBuf;
use super::types::{
    CollectedClauses, ColumnProvenance, DomainColumnAlignment, ExactColumn, ExactField,
    FactKeyColumn, Proof, RowDerivation, SourceColumnInfo, TreeDepth,
};
use crate::screen::concepts::clauses::constants::{FIELD_PREFIX, KIND_PREFIX};
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::CertificateFacts;
use crate::screen::concepts::compile::types::FactAvailability;
use crate::screen::types::Availability;
use crate::screen::types::LocationColumn;
use crate::screen::types::ScreenLanguage;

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
    RuleClausesServicePort, WordClausesServicePort,
};
use crate::screen::types::{
    ExactInputs, ProgramRequirementSlot, ScreenCount, ScreenPoint, ScreenRequirements,
    ScreenTarget, TargetCacheKey,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::compare::types::Function;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::ColumnOrigin;
use ryo_operators::prepare::types::Gate;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RowFailure;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepTest;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundReadsView;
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
            inline: [ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Other,
            }; INLINE_EXACT_COLUMNS],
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

/// Catalog-backed exact analysis for witness preparation and root certification.
#[derive(Debug)]
pub(super) struct ExactService<Cat, Op, I> {
    /// Catalogs and recorder shared by every step of exact analysis.
    inputs: ExactInputs<Cat, Op, I>,
}

impl<Cat, Op, I> ExactService<Cat, Op, I>
where
    I: Instruments,
    Cat: Catalog,
    Op: OperatorCatalog,
{
    /// Map a tree relation's physical column to its depth and output field.
    fn tree_column(
        &self,
        form: TreeForm,
        phys: ColumnNumber,
        kind: CellKind,
    ) -> Option<ExactColumn> {
        let (depth, field) = match form {
            TreeForm::Elements if u32::from(phys) == TREE_ID_COLUMN => {
                (TreeDepth(0_u8), ExactField::Location(LocationColumn::Node))
            }
            TreeForm::Edges if u32::from(phys) == EDGE_PARENT_COLUMN => {
                (TreeDepth(1_u8), ExactField::Location(LocationColumn::Node))
            }
            TreeForm::Edges if u32::from(phys) == EDGE_CHILD_COLUMN => {
                (TreeDepth(0_u8), ExactField::Location(LocationColumn::Node))
            }
            TreeForm::Elements | TreeForm::Places | TreeForm::Edges => {
                (TreeDepth(0_u8), self.field_from_kind(kind))
            }
            TreeForm::TokenLinks => return None,
        };
        Some(ExactColumn { depth, field })
    }

    /// Constructs an exact analyzer owning its `Catalog` and `OperatorCatalog` collaborators.
    #[must_use = "Pass the selected analyzer to the screen at construction."]
    pub(super) const fn new(catalog: Cat, operators: Op, instruments: I) -> Self {
        Self {
            inputs: ExactInputs {
                catalog,
                operators,
                instruments,
            },
        }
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
                    let own_tree = self.inputs.catalog.covers_own_tree_for(*relation, expands)
                        == TreeCoverage::OwnTree;
                    if !own_tree {
                        return None;
                    }
                    let physical =
                        Option::<ColumnNumber>::from(self.physical_column(columns, column))?;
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
        let rel_col = *self.inputs.catalog.columns(relation).get(col_idx)?;
        let rel_name = self.inputs.catalog.name(relation);
        let col_name = self.inputs.catalog.column_name(rel_col);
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
        let Ok(plan) = ProgramPlanView::from((programs, rule)).0 else {
            return RuleRequirements::default();
        };
        let symbols = ProgramSymbolsView::from(programs).0;
        let Ok(emit) = ProgramEmitView::from((programs, rule)).0 else {
            return RuleRequirements::default();
        };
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
            identifier(&candidates, &mut forms);
            let allowed: FxHashSet<ClauseSpelling> = all_spellings
                .into_iter()
                .zip(forms)
                .filter_map(|(word, form)| (form == WordForm::Identifier).then_some(word))
                .collect();
            for clause in collected.words.items {
                if clause.0.iter().all(|word| allowed.contains(word)) {
                    kept_words &= clause;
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
        tests: &[StepTest],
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
                    && let Some(clause) = Option::from(self.ends_with_last_segment_clause(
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
                self.trace_column_provenance(ctx.plan, node, test.input, test.column, ctx.offers);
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
                    if let Some(clause) = Option::from(self.plain_spelled_clause(
                        ctx.symbols,
                        &test.literals,
                        Spelling::Whole,
                    )) {
                        out.words &= &ClauseList::singleton(clause);
                    }
                }
                ColumnProvenance::FactColumn { relation, column } => {
                    if let Some(spelling) =
                        self.declared_word_spelling(relation, column, ctx.source_words)
                        && let Some(clause) = Option::from(self.plain_spelled_clause(
                            ctx.symbols,
                            &test.literals,
                            spelling,
                        ))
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
        match self.inputs.operators.name(call) {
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

impl<Cat: Catalog, Op, I> RelationFactsServicePort for ExactService<Cat, Op, I> {
    /// Returns the row scope of `relation`.
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.inputs.catalog.scope_of(relation)
    }

    /// Returns the fact form of `relation`.
    fn fact_form(&self, relation: Relation) -> FactForm {
        self.inputs.catalog.fact_form(relation)
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> SourceMetadataServicePort
    for ExactService<Cat, Op, I>
{
    /// Resolves the [`OperatorName`] of `call` via the owned `OperatorCatalog`.
    fn operator_name(&self, call: &OperatorCall) -> OperatorName {
        self.inputs.operators.name(call)
    }

    /// Reports whether `relation` covers the file's own syntax tree under `expands`.
    fn covers_own_tree(&self, relation: Relation, expands: Expansions) -> TreeCoverage {
        self.inputs.catalog.covers_own_tree_for(relation, expands)
    }

    /// Returns the tree reading form of `relation`.
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.inputs.catalog.tree_reading(relation)
    }

    /// Resolves the physical key column ordinal for a keyed filled relation, when present.
    fn key_column_for(&self, relation: Relation, form: FactForm) -> FactKeyColumn {
        match form {
            FactForm::Filled {
                key: FilledKey::Unique(col) | FilledKey::Many(col),
                ..
            } => {
                let Some(pos) = self
                    .inputs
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

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> ColumnAnalysisServicePort
    for ExactService<Cat, Op, I>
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
                let cols = self.inputs.catalog.columns(*relation);
                let kinds = self.inputs.catalog.kinds(*relation);
                cols.iter().enumerate().find_map(|(idx, &col)| {
                    if <&str>::from(self.inputs.catalog.column_name(col)) == expected {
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
                let cols = self.inputs.catalog.columns(*relation);
                let kinds = self.inputs.catalog.kinds(*relation);
                if columns.is_empty() {
                    cols.iter().enumerate().find_map(|(idx, &col)| {
                        if <&str>::from(self.inputs.catalog.column_name(col)) == expected {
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
                        if <&str>::from(self.inputs.catalog.column_name(col)) == expected {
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
                self.inputs.catalog.kinds(*relation).get(idx).copied()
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
                self.inputs.catalog.kinds(*relation).get(phys_idx).copied()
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
        mut node: PlanNodeId,
        mut input: InputNumber,
        mut column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> ColumnProvenance {
        let mut visited = FxHashSet::default();
        while visited.insert((node, input, column)) {
            let sources = PreparedNode::from((plan, node)).sources;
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
                    let own_tree = self.inputs.catalog.covers_own_tree_for(*relation, expands)
                        == TreeCoverage::OwnTree;
                    if own_tree {
                        match Option::<ColumnNumber>::from(self.physical_column(columns, column)) {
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
                    let own_tree = self.inputs.catalog.covers_own_tree_for(*relation, expands)
                        == TreeCoverage::OwnTree;
                    if own_tree
                        && Option::<ColumnNumber>::from(self.physical_column(columns, column))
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
                    let up_summary = PreparedNode::from((plan, *upstream)).summary;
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

    /// Checks whether `test_column` and `domain_column` on `(node, input)` trace along the exact
    /// same upstream branch path to the same own-tree node or edge row.
    fn domain_column_alignment(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        input: InputNumber,
        test_column: ColumnNumber,
        domain_column: ColumnNumber,
        offers: &FxHashMap<Relation, TargetOffer>,
    ) -> DomainColumnAlignment {
        let Some(test_origin) =
            self.trace_tree_column_origin(plan, node, input, test_column, offers)
        else {
            return DomainColumnAlignment::Different;
        };
        let Some(dom_origin) =
            self.trace_tree_column_origin(plan, node, input, domain_column, offers)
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
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> RuleClausesServicePort
    for ExactService<Cat, Op, I>
{
    /// Looks up or computes file requirements for `rule` under `target` using a per-program lock.
    fn cached_rule_requirements(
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

    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive shape and word clauses.
    fn collect_rule_clauses(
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
                        let sub = self.collect_rule_clauses(ctx, *upstream, memo, active);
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
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> BindingRequirementsServicePort
    for ExactService<Cat, Op, I>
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
            .inputs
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
            entries.push(DerivedBindingRequirements {
                binding: entry.binding,
                requirements: lookup.requirements,
            });
        }
        self.inputs.instruments.leave(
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
    for ExactService<Cat, Op, I>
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
            } => {
                let kinds = self.inputs.catalog.kinds(*relation);
                let col_count = if columns.is_empty() {
                    kinds.len()
                } else {
                    columns.len()
                };
                let mut cols = ExactColumnsBuf::default();
                let mut derivation = RowDerivation::Pure;
                for logical_idx in 0_usize..col_count {
                    let Some(phys) =
                        col_num_from_index(Count::from(logical_idx)).and_then(|logical| {
                            Option::<ColumnNumber>::from(self.physical_column(columns, logical))
                        })
                    else {
                        return Proof::Unproven;
                    };
                    let Ok(phys_idx) = usize::try_from(u32::from(phys)) else {
                        return Proof::Unproven;
                    };
                    let Some(&kind) = kinds.get(phys_idx) else {
                        return Proof::Unproven;
                    };
                    let Some(column) = self.tree_column(*form, phys, kind) else {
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
                })
            }
            BoundSource::Catalog { relation, .. } => {
                let Some(fact) = program
                    .facts
                    .iter()
                    .find(|entry| entry.relation == *relation)
                else {
                    return Proof::Unproven;
                };
                if fact.exact != ExactEligibility::Eligible {
                    return Proof::Unproven;
                }
                let Some(key_col) = fact.key_column else {
                    return Proof::Unproven;
                };
                let kinds = self.inputs.catalog.kinds(*relation);
                let mut cols = ExactColumnsBuf::default();
                let mut derivation = RowDerivation::Pure;
                for (idx, &kind) in kinds.iter().enumerate() {
                    let Some(col_num) = col_num_from_index(Count::from(idx)) else {
                        return Proof::Unproven;
                    };
                    let field = match kind {
                        CellKind::Node if col_num == key_col => {
                            ExactField::Location(LocationColumn::Node)
                        }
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
                })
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
        let shape_cols = Shape::as_ref(PreparedNode::from((plan, node)).shape);
        let mut cols = ExactColumnsBuf::default();
        let mut derivation = RowDerivation::Pure;
        for col_idx in 0_usize..shape_cols.len() {
            let Some(origin) = summary.columns.get(col_idx) else {
                return Proof::Unproven;
            };
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == single_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return Proof::Unproven;
                    };
                    let Some(&projected) = parent_row.columns.get(idx) else {
                        return Proof::Unproven;
                    };
                    projected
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
        Proof::Proven(ExactRowState {
            nodes: node_domain,
            guard: parent_row.guard,
            extra_facts: parent_row.extra_facts.clone(),
            columns: cols.into_arc(),
            derivation,
        })
    }
}

impl<Cat, Op, I> ProjectExactServicePort for ExactService<Cat, Op, I> {
    /// Projects exact row columns from a single surviving input side (`kept_input`) through
    /// `node`'s `summary.columns`, rejecting if any `Location` column would come from another input
    /// or if a strict subset projection omits a depth-0 node identity column.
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
        for (col_idx, shape_col) in shape_cols.iter().enumerate() {
            let Some(origin) = summary.columns.get(col_idx) else {
                return Proof::Unproven;
            };
            let exact_col = match *origin {
                ColumnOrigin::Input { input, column } if input == kept_input => {
                    let Ok(idx) = usize::try_from(u32::from(column)) else {
                        return Proof::Unproven;
                    };
                    let Some(&projected) = parent_row.columns.get(idx) else {
                        return Proof::Unproven;
                    };
                    projected
                }
                ColumnOrigin::Input { .. } => {
                    // Reject if a Location column (File/Node/Span) is taken from a non-kept side.
                    if self.field_from_kind(shape_col.kind) != ExactField::Other {
                        return Proof::Unproven;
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
        if require_node_id == Presence::Present && !has_depth0_node {
            return Proof::Unproven;
        }
        Proof::Proven(ExactRowState {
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
    fn project_exact_same_node(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        inputs: [&ExactRowState; 2],
        out_domain: DomainId,
        guard: NeedId,
        extra_facts: Box<[FactSlot]>,
    ) -> Proof<ExactRowState> {
        let summary = PreparedNode::from((plan, node)).summary;
        let shape_cols = Shape::as_ref(PreparedNode::from((plan, node)).shape);
        let mut cols = ExactColumnsBuf::default();
        let mut derivation = RowDerivation::Pure;
        let mut has_depth0_node = false;
        for col_idx in 0_usize..shape_cols.len() {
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
                    let Some(&projected) = parent.columns.get(idx) else {
                        return Proof::Unproven;
                    };
                    projected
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
            return Proof::Unproven;
        }
        Proof::Proven(ExactRowState {
            nodes: out_domain,
            guard,
            extra_facts,
            columns: cols.into_arc(),
            derivation,
        })
    }
}

impl<Cat, Op, I> WordClausesServicePort for ExactService<Cat, Op, I> {
    /// Builds one word clause from `GlobAny` `literals` using `spelling`, allowing prefix `*`/`?`
    /// wildcards ahead of the final separator for `Spelling::LastSegment` when the last segment is exact.
    fn plain_spelled_clause(
        &self,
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
    /// Builds one word clause from `EndsWith` `literals` for a `Spelling::LastSegment(sep)` column
    /// when every suffix literal contains `sep` followed by a non-empty last segment.
    fn ends_with_last_segment_clause(
        &self,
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
}

impl<Cat, Op, I> ColumnMappingServicePort for ExactService<Cat, Op, I> {
    /// Maps a projected tree column ordinal to its physical native column ordinal.
    fn physical_column(
        &self,
        columns: &[ColumnNumber],
        column: ColumnNumber,
    ) -> Proof<ColumnNumber> {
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
}

impl<Cat, Op, I> ClassifyFieldServicePort for ExactService<Cat, Op, I> {
    /// Maps a table `CellKind` to its [`ExactField`] when unambiguous.
    fn field_from_kind(&self, kind: CellKind) -> ExactField {
        match kind {
            CellKind::File => ExactField::Location(LocationColumn::File),
            CellKind::Node => ExactField::Location(LocationColumn::Node),
            CellKind::Span => ExactField::Location(LocationColumn::Span),
            CellKind::Symbol | CellKind::Number | CellKind::Flag => ExactField::Other,
        }
    }
}

impl<Cat: Catalog, Op: OperatorCatalog, I: Instruments> ExactServicePort
    for ExactService<Cat, Op, I>
{
    /// Finalizes a [`RootCertificate`] if `row` certifies pure depth-zero location columns.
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
        let mut has_file = false;
        let mut has_span = false;
        for col in row.columns.iter() {
            if col.depth != TreeDepth(0_u8) {
                return Proof::Unproven;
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
