//! Exact-certificate derivation and catalog-backed column provenance analysis.

use super::types::{
    ColumnProvenance, ExactColumn, ExactField, LocationColumn, RowDerivation, TreeDepth,
};
use crate::screen::concepts::clauses::service::{is_wildcard_free, language_offers};
use crate::screen::concepts::clauses::types::{
    CachedRequirementLookup, ClauseBinding, ClauseList, ClauseSpelling, DerivedBindingRequirements,
    DerivedRequirements, InsertionState, RawClause, RuleRequirements, UnsatisfiableFlag,
};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, ExactEligibility, ExactRowState, FactSlot, NEED_EMPTY, RootCertificate,
    RootIndex, TargetOffer, WitnessProgram,
};
use crate::screen::types::{
    ProgramRequirementSlot, ScreenRequirements, ScreenTarget, TargetCacheKey,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{SourceWords, WordForm};
use ryo_operators::{
    BoundSource, ColumnOrigin, Function, Gate, InputNumber, OperatorCatalog, OperatorName,
    PlanNodeId, PreparedProgram, RowFailure, RuleOrdinal, TreeForm,
};
use ryo_programs::{BoundPrograms, Programs};
use ryo_relations::{
    Catalog, Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage, TreeReading,
};
use ryo_symbols::{FrozenDictionary, Lookup as _};
use ryo_table::{CellKind, ColumnNumber, Count, NameText, Shape};
use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};

/// Physical column index of `text` in `TreeForm::Elements` (`id, kind, text, file, span`).
const TREE_TEXT_COLUMN: u32 = 2_u32;

/// Whether a step preserves exact row identity for certificate propagation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdentityPreservation {
    /// Preserves exact row identity.
    Preserving,
    /// May alter, drop, or combine rows.
    NonPreserving,
}

/// Sub-service owning the injected `Catalog` and `OperatorCatalog` collaborators for provenance and relation queries.
#[derive(Debug)]
pub(crate) struct ExactAnalyzer<Cat, Op> {
    /// Injected catalog lookup collaborator.
    catalog: Cat,
    /// Injected operator catalog resolving operator names.
    operators: Op,
}

impl<Cat, Op> ExactAnalyzer<Cat, Op>
where
    Cat: Catalog,
    Op: OperatorCatalog,
{
    /// Constructs an exact analyzer owning its `Catalog` and `OperatorCatalog` collaborators.
    #[must_use = "Store ExactAnalyzer inside WitnessCompiler to query catalog provenance."]
    pub(crate) const fn new(catalog: Cat, operators: Op) -> Self {
        Self { catalog, operators }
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
                    if own_tree
                        && physical_column(columns, column)
                            == Some(ColumnNumber::from(TREE_TEXT_COLUMN))
                    {
                        return ColumnProvenance::SourceText;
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
                        form: TreeForm::Edges | TreeForm::Places | TreeForm::TokenLinks,
                        ..
                    }
                    | BoundSource::Other,
                )
                | None => return ColumnProvenance::Other,
            }
        }
        ColumnProvenance::Other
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
        let raw_list = self.collect_word_clauses(
            plan,
            root_node,
            symbols,
            &offers,
            &mut FxHashMap::default(),
            &mut FxHashSet::default(),
        );
        if raw_list.items.is_empty() {
            return RuleRequirements::default();
        }
        let mut kept_words = ClauseList::default();
        if let SourceWords::Declared { identifier, .. } = language.words {
            let all_spellings: Vec<ClauseSpelling> = raw_list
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
            for clause in raw_list.items {
                if clause.0.iter().all(|word| allowed.contains(word)) {
                    kept_words.push_clause(clause);
                }
            }
        }
        RuleRequirements {
            unsatisfiable: UnsatisfiableFlag::Satisfiable,
            shape: ClauseList::default(),
            words: kept_words,
        }
    }

    /// Walks a rule's own prepared graph to derive conjunctive/disjunctive literal word clauses.
    pub(crate) fn collect_word_clauses(
        &self,
        plan: &PreparedProgram,
        node: PlanNodeId,
        symbols: &FrozenDictionary,
        offers: &FxHashMap<Relation, TargetOffer>,
        memo: &mut FxHashMap<PlanNodeId, ClauseList>,
        active: &mut FxHashSet<PlanNodeId>,
    ) -> ClauseList {
        if let Some(cached) = memo.get(&node) {
            return cached.clone();
        }
        if !active.insert(node) {
            return ClauseList::default();
        }
        let sources = ryo_operators::prepare::service::sources(plan, node);
        let summary = ryo_operators::prepare::service::summary(plan, node);
        let mut out = match &summary.gate {
            Gate::Always => ClauseList::default(),
            Gate::AllOf(required) => {
                let mut acc = ClauseList::default();
                for &input_num in &required.0 {
                    if let Some(BoundSource::Node(upstream)) = sources.get(usize::from(input_num)) {
                        let sub = self
                            .collect_word_clauses(plan, *upstream, symbols, offers, memo, active);
                        acc.include(&sub);
                    }
                }
                acc
            }
            Gate::AnyOf(branches) => {
                let mut iter = branches.0.iter();
                let Some(&first_num) = iter.next() else {
                    let _removed = active.remove(&node);
                    let _old = memo.insert(node, ClauseList::default());
                    return ClauseList::default();
                };
                let mut acc = match sources.get(usize::from(first_num)) {
                    Some(BoundSource::Node(upstream)) => {
                        self.collect_word_clauses(plan, *upstream, symbols, offers, memo, active)
                    }
                    Some(
                        BoundSource::Tree { .. } | BoundSource::Catalog { .. } | BoundSource::Other,
                    )
                    | None => ClauseList::default(),
                };
                for &branch_num in iter {
                    let sub = match sources.get(usize::from(branch_num)) {
                        Some(BoundSource::Node(upstream)) => self
                            .collect_word_clauses(plan, *upstream, symbols, offers, memo, active),
                        Some(
                            BoundSource::Tree { .. }
                            | BoundSource::Catalog { .. }
                            | BoundSource::Other,
                        )
                        | None => ClauseList::default(),
                    };
                    acc = acc.either(&sub);
                }
                acc
            }
        };
        for test in &summary.tests {
            if test.function != Function::GlobAny
                || test.literals.is_empty()
                || self.trace_column_provenance(plan, node, test.input, test.column, offers)
                    != ColumnProvenance::SourceText
            {
                continue;
            }
            let mut alts = BTreeSet::new();
            let mut all_plain = true;
            for &word_id in &test.literals {
                let text = symbols.text(word_id);
                let bytes: &[u8] = text.into();
                if let Ok(spelling) = core::str::from_utf8(bytes)
                    && !spelling.is_empty()
                    && is_wildcard_free(text) == ryo_tree::Presence::Present
                {
                    let _inserted = alts.insert(ClauseSpelling(Box::from(spelling)));
                } else {
                    all_plain = false;
                    break;
                }
            }
            if all_plain && !alts.is_empty() {
                out.include(&ClauseList::singleton(RawClause(Arc::new(alts))));
            }
        }
        let _removed = active.remove(&node);
        let _old = memo.insert(node, out.clone());
        out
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
            entries.push(DerivedBindingRequirements {
                binding: entry.binding,
                requirements: lookup.requirements,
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
        input_rows: &[Option<ExactRowState>],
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
        let parent_row = input_rows.get(usize::from(single_input))?.as_ref()?;
        let shape_cols =
            ryo_table::table::service::columns(ryo_operators::prepare::service::shape(plan, node));
        let mut cols = Vec::with_capacity(shape_cols.len());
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
            columns: cols.into_boxed_slice(),
            derivation,
        })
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

/// Derives an initial [`ExactRowState`] for a direct tree or exact-fact base source.
#[must_use = "Attach the exact row state to the node's proof table when eligible."]
pub(crate) fn base_exact_row(
    source: &BoundSource,
    shape: &Shape,
    node_domain: DomainId,
    program: &WitnessProgram,
) -> Option<ExactRowState> {
    match source {
        BoundSource::Tree { form, .. } => {
            if !matches!(
                form,
                TreeForm::Elements | TreeForm::Places | TreeForm::Edges
            ) {
                return None;
            }
            let shape_cols = ryo_table::table::service::columns(shape);
            let mut cols = Vec::with_capacity(shape_cols.len());
            let mut derivation = RowDerivation::Pure;
            let mut node_seen = false;
            for shape_col in shape_cols {
                let field = field_from_kind(shape_col.kind);
                let depth = if matches!(form, TreeForm::Edges)
                    && field == ExactField::Location(LocationColumn::Node)
                    && !node_seen
                {
                    node_seen = true;
                    TreeDepth(1_u8)
                } else {
                    TreeDepth(0_u8)
                };
                if field == ExactField::Other {
                    derivation = RowDerivation::HasDerived;
                }
                cols.push(ExactColumn { depth, field });
            }
            Some(ExactRowState {
                nodes: node_domain,
                guard: NEED_EMPTY,
                columns: cols.into_boxed_slice(),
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
            let shape_cols = ryo_table::table::service::columns(shape);
            let mut cols = Vec::with_capacity(shape_cols.len());
            let mut derivation = RowDerivation::Pure;
            for shape_col in shape_cols {
                let field = field_from_kind(shape_col.kind);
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
                columns: cols.into_boxed_slice(),
                derivation,
            })
        }
        BoundSource::Node(_) | BoundSource::Other => None,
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
    for col in &row.columns {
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
    Some(RootCertificate {
        root,
        nodes: row.nodes,
        guard: row.guard,
        facts: facts.into_boxed_slice(),
        columns: columns.into_boxed_slice(),
    })
}
