//! Constructed [`RuleEvalService`] owning operator evaluation, restricted-frame execution,
//! incomplete-read propagation, column-based row location, and file-local emit publication.

use super::types::{
    EvalNodeSpec, LentFile, LocalEmitRequest, MaterializedCut, NodeEvalContext, NodeRunRequest,
};
use crate::scan::concepts::answers::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerWords, NodeOrigin,
    PublishAnswers,
};
use crate::scan::concepts::completeness::service::CompletenessService;
use crate::scan::concepts::completeness::types::{IncompleteRead, IncompleteScope};
use crate::scan::concepts::crossing_origins::service::table_row_count;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, FileResources, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer};
use crate::scan::concepts::screening_pass::types::LentWalk;
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{ScanOutcome, ScanPoint};
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_language::{FactSource, NumberedFile, Symbols};
use ryo_operators::{
    BoundSource, FieldWords, FileBuffers, NodeTable, OperatorCatalog, OperatorFault, OperatorName,
    PlanNodeId, PreparedProgram, Run,
};
use ryo_relations::{FileId, Relation, RelationName, RowScope, TreeReading};
use ryo_symbols::Dictionary;
use ryo_table::{
    ByteSpan, CellKind, ColumnNumber, ColumnRead as _, Offset, Position, RowNumber, Shape,
    StoredRead as _, TableColumns as _, Tables,
};
use ryo_tree::{FileTree, Line, LineColumn, Presence, TreeRead as _};
use std::cell::RefCell;

impl<'a, F> LentFile<'a, F>
where
    F: FactSource,
{
    /// Unpacks a lent `NumberedFile` and its `Symbols` arena into a [`LentFile`].
    #[must_use = "Pass LentFile into EvaluationService::evaluate_file_body."]
    pub(crate) fn from_numbered(file: NumberedFile<'a, F>, symbols: &'a mut Symbols) -> Self {
        let NumberedFile {
            tree,
            words,
            fact_words,
            named_words,
            fields,
            completeness,
            notes,
            facts,
        } = file;
        Self {
            tree,
            words,
            fact_words,
            named_words,
            fields,
            completeness,
            notes,
            facts,
            symbols,
        }
    }
}

impl<'a, F> LentFile<'a, F>
where
    F: FactAccess,
{
    /// Re-borrows this lent file as a [`LentWalk`] for `ScreeningPass::pass`.
    #[must_use = "Pass LentWalk into FileLend::Lent."]
    pub(crate) fn as_walk(&mut self) -> LentWalk<'_, 'a, F> {
        LentWalk {
            tree: self.tree,
            words: self.words,
            fact_words: self.fact_words,
            named_words: self.named_words,
            fields: self.fields,
            completeness: self.completeness,
            notes: self.notes,
            facts: self.facts,
            symbols: self.symbols,
        }
    }
}

/// Records one `(input, scope)` pair in `out` if not already present.
fn push_incomplete(
    seen: &mut FxHashSet<IncompleteRead>,
    out: &mut Vec<IncompleteRead>,
    input: PlanNodeId,
    scope: IncompleteScope,
) {
    let entry = IncompleteRead { input, scope };
    if seen.insert(entry) {
        out.push(entry);
    }
}

/// Computes the uncertainty scope for a catalog relation read on `file`.
fn catalog_scope(catalog: &CatalogSnapshot, relation: Relation, file: FileId) -> IncompleteScope {
    if catalog.scope_of(relation) == RowScope::Project {
        IncompleteScope::Repository
    } else {
        IncompleteScope::File(file)
    }
}

/// Location column ordinal and cell kind inspected during row placement.
#[derive(Clone, Copy)]
struct LocationColumnSpec {
    /// Column kind (`Span` or `Node`).
    kind: CellKind,
    /// Physical column ordinal in the emit table.
    column: ColumnNumber,
}

/// Locates every row of `table` by reading its first valid `Span` or `Node` column through column
/// cursors (`reader.column(col).at(row)`), incurring zero scalar `owned_cell` crossings.
#[must_use = "Pass the located AnswerPlace slice into AnswerTable::publish."]
pub(crate) fn locate_answer_rows<S>(
    buffers: &mut FileBuffers<S>,
    table: &S::Table,
    shape: &Shape,
    tree: &FileTree,
    mut place_span: impl FnMut(ByteSpan) -> AnswerPlace,
) -> Vec<AnswerPlace>
where
    S: Tables,
{
    let columns = ryo_table::table::service::columns(shape);
    let reader = ryo_operators::run::service::read(buffers, table);
    let row_count = usize::from(reader.rows());
    let loc_cols: Vec<LocationColumnSpec> = columns
        .iter()
        .enumerate()
        .filter(|&(_, col)| matches!(col.kind, CellKind::Span | CellKind::Node))
        .map(|(idx, col)| LocationColumnSpec {
            kind: col.kind,
            column: ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
        })
        .collect();
    let elem_count = usize::from(tree.element_count());
    let mut places = Vec::with_capacity(row_count);
    for row_idx in 0_usize..row_count {
        let row = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
        let mut found = AnswerPlace {
            line: Line::from(0_u32),
            column: LineColumn::from(0_u32),
        };
        for spec in &loc_cols {
            let raw = u64::from(reader.column(spec.column).at(row));
            if raw == NULL_WORD {
                continue;
            }
            let span = match spec.kind {
                CellKind::Span => {
                    let start = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
                    let end = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
                    Some(ByteSpan {
                        start: Offset::from(start),
                        end: Offset::from(end),
                    })
                }
                CellKind::Node => {
                    let pos = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
                    (usize::try_from(pos).unwrap_or(usize::MAX) < elem_count)
                        .then(|| tree.span_of(Position::from(pos)))
                }
                CellKind::File | CellKind::Symbol | CellKind::Number | CellKind::Flag => None,
            };
            if let Some(span) = span {
                let place = place_span(span);
                if u32::from(place.line) != 0_u32 || u32::from(place.column) != 0_u32 {
                    found = place;
                    break;
                }
            }
        }
        places.push(found);
    }
    places
}

/// Builds a [`FileInputs`] view for operator evaluation with an optional lent provider.
fn build_eval_inputs<'a, 'f, S, F>(
    ctx: &'a NodeEvalContext<'a, S>,
    cache: &'a FileFactCache<S>,
    view_dict: &'a Dictionary,
    provider: Option<LentProvider<'a, 'f, F>>,
    refusal_out: &'a RefCell<Option<FileRefusal>>,
) -> FileInputs<'a, 'f, S, F>
where
    S: Tables,
    F: FactAccess,
{
    let parse = if ctx.syntax_rejected == Presence::Present {
        ParseRecovery::Recovered
    } else {
        ParseRecovery::Whole
    };
    let cov = if ctx.syntax_rejected == Presence::Present {
        ProjectionCoverage::Partial
    } else {
        ProjectionCoverage::Complete
    };
    FileInputs {
        file: ctx.file,
        path: ctx.path,
        source: ctx.source_bytes,
        tree: ctx.tree,
        parse,
        completeness: Completeness {
            kinds: cov,
            fields: cov,
            words: cov,
        },
        position_words: None,
        kind_words: ctx.group.kind_words.as_slice(),
        field_words: FieldWords::Fixed(ctx.group.fixed_field_words.as_slice()),
        text_kinds: &ctx.group.text_kinds,
        bound: &ctx.group.bound,
        catalog: ctx.catalog,
        reader_store: ctx.reader_store,
        cache,
        provider,
        hosted: ctx.hosted,
        binding_hosted: ctx.binding_hosted,
        named_tables: ctx.named_tables,
        named_errors: ctx.named_errors,
        project_tables: ctx.project_tables,
        run_words_view: RunWordsView::Borrowed(view_dict),
        lazy_buffers: None,
        refusal_out: Some(refusal_out),
        walk: ctx.walk,
        file_language: ctx.file_language,
        demanded_catalog: RefCell::new(Vec::new()),
    }
}

/// Bundled plan/node/restriction slices for [`RuleEvalService::run_restricted`].
struct RestrictedRun<'a> {
    /// Prepared merged operator graph.
    plan: &'a PreparedProgram,
    /// Target plan node ordinal.
    node: PlanNodeId,
    /// Incomplete reads triggering restriction.
    incomplete: &'a [IncompleteRead],
}

/// Constructed sub-service owning the completeness service and measuring adapter for per-rule evaluation.
pub(crate) struct RuleEvalService<Runner, Op, I> {
    /// Completeness service owning the operator runner and operator catalog.
    completeness: CompletenessService<Runner, Op>,
    /// Measuring adapter.
    instruments: I,
}

impl<Runner, Op, I> core::fmt::Debug for RuleEvalService<Runner, Op, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(RuleEvalService))
            .finish_non_exhaustive()
    }
}

impl<Runner, Op, I> RuleEvalService<Runner, Op, I>
where
    Op: OperatorCatalog,
    I: Instruments,
{
    /// Constructs a [`RuleEvalService`] owning `runner`, `operators`, and `instruments`.
    #[must_use = "Store RuleEvalService inside RuleDispatchService."]
    pub(crate) fn new(runner: Runner, operators: Op, instruments: I) -> Self {
        Self {
            completeness: CompletenessService::new(runner, operators),
            instruments,
        }
    }

    /// Builds [`IncompleteRead`] entries for every partial or syntax-incomplete input reaching `root`.
    #[must_use = "Pass the built IncompleteRead slice to RuleEvalService::run_node_with_optional_restriction."]
    pub(crate) fn build_incomplete_reads(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        catalog: &CatalogSnapshot,
        file: FileId,
        syntax_rejected: Presence,
        partials: &[PartialRead],
    ) -> Vec<IncompleteRead> {
        if partials.is_empty() && syntax_rejected == Presence::Absent {
            return Vec::new();
        }
        let mut partial_catalog: FxHashSet<Relation> = FxHashSet::default();
        let mut partial_names: FxHashSet<RelationName> = FxHashSet::default();
        for partial in partials {
            if let Some(rel) = partial.catalog_relation() {
                let _inserted = partial_catalog.insert(rel);
            }
            if let Some(name) = partial.named_relation() {
                let _inserted = partial_names.insert(name.clone());
            }
        }
        let mut visited: FxHashSet<PlanNodeId> = FxHashSet::default();
        let mut stack = vec![root];
        let mut seen_out: FxHashSet<IncompleteRead> = FxHashSet::default();
        let mut out = Vec::new();
        while let Some(node_id) = stack.pop() {
            if !visited.insert(node_id) {
                continue;
            }
            for &src in ryo_operators::prepare::service::inputs(plan, node_id) {
                stack.push(src);
            }
            for source in ryo_operators::prepare::service::sources(plan, node_id) {
                match source {
                    BoundSource::Tree { relation, .. } => {
                        if syntax_rejected == Presence::Present {
                            push_incomplete(
                                &mut seen_out,
                                &mut out,
                                node_id,
                                IncompleteScope::File(file),
                            );
                        }
                        let rel_name = catalog.name(*relation);
                        if partial_catalog.contains(relation)
                            || rel_name
                                .as_ref()
                                .is_some_and(|name| partial_names.contains(name))
                        {
                            let scope = catalog_scope(catalog, *relation, file);
                            push_incomplete(&mut seen_out, &mut out, node_id, scope);
                        }
                    }
                    BoundSource::Catalog { relation, .. } => {
                        let rel_name = catalog.name(*relation);
                        if partial_catalog.contains(relation)
                            || rel_name
                                .as_ref()
                                .is_some_and(|name| partial_names.contains(name))
                        {
                            let scope = catalog_scope(catalog, *relation, file);
                            push_incomplete(&mut seen_out, &mut out, node_id, scope);
                        }
                        if syntax_rejected == Presence::Present
                            && catalog.tree_reading(*relation) != TreeReading::Filled
                        {
                            push_incomplete(
                                &mut seen_out,
                                &mut out,
                                node_id,
                                IncompleteScope::File(file),
                            );
                        }
                    }
                    BoundSource::Other => {
                        let call = ryo_operators::prepare::service::call(plan, node_id);
                        if !partial_names.is_empty()
                            && self.completeness.operators().name(call) == OperatorName::Base
                        {
                            push_incomplete(
                                &mut seen_out,
                                &mut out,
                                node_id,
                                IncompleteScope::File(file),
                            );
                        }
                    }
                    BoundSource::Node(_) => {}
                }
            }
        }
        out
    }

    /// Evaluates `node` directly when `incomplete` is empty, or inside `with_restricted_frame` +
    /// `restrict_uncertain` otherwise, executing `after` while the active frame's result is still live.
    ///
    /// If a lazy fill records a new partial read during an initially unrestricted run, re-evaluates
    /// inside `with_restricted_frame` + `restrict_uncertain` so uncertain rows are still withheld.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FileRefusal`] from fill/provider failures, or wraps other [`OperatorFault`]s.
    pub(crate) fn run_node_with_optional_restriction<S, F, T>(
        &self,
        req: &NodeRunRequest<'_, S>,
        partials: &mut Vec<PartialRead>,
        worker_group: &mut GroupWorkerState<S>,
        lent: &mut Option<LentFile<'_, F>>,
        after: impl FnOnce(&mut FileBuffers<S>, &Dictionary, &[PartialRead]) -> T,
    ) -> Result<T, FileRefusal>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        let NodeRunRequest { plan, node, ctx } = *req;
        let incomplete = self.build_incomplete_reads(
            plan,
            node,
            ctx.catalog,
            ctx.file,
            ctx.syntax_rejected,
            partials,
        );
        let absent_id = match ctx.group.absent {
            AbsentWord::Known(id) => id,
            AbsentWord::Missing => ryo_symbols::TextId::from(0_u32),
        };
        let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
        let refusal_cell = RefCell::new(None);
        let view_dict = ryo_symbols::intern::service::seeded(&ctx.group.dictionary);
        let spec = EvalNodeSpec {
            plan,
            node,
            incomplete: &incomplete,
            ctx,
            cache: &worker_group.fact_cache,
        };

        let result = if let Some(lent_file) = lent {
            let facts_cell = RefCell::new(&mut *lent_file.facts);
            let file_words_cell = RefCell::new(&mut *lent_file.fact_words);
            let provider = LentProvider {
                facts: &facts_cell,
                file_words: &file_words_cell,
                language: ctx.language_name,
                bounds: ctx.bounds,
                reserved: &worker_group.reserved,
                word_cache: &word_cache_cell,
            };
            let mut inputs = build_eval_inputs(
                ctx,
                &worker_group.fact_cache,
                &view_dict,
                Some(provider),
                &refusal_cell,
            );
            let mut resources = FileResources {
                symbols: &mut worker_group.dictionary,
                paths: ctx.paths,
                absent: absent_id,
                source: ctx.source_bytes,
                facts: Some(&facts_cell),
                file_words: Some(&file_words_cell),
            };
            self.eval_and_consume(
                &spec,
                partials,
                &mut worker_group.buffers,
                &mut inputs,
                &mut resources,
                after,
            )
        } else {
            let mut inputs = build_eval_inputs::<S, F>(
                ctx,
                &worker_group.fact_cache,
                &view_dict,
                None,
                &refusal_cell,
            );
            let mut resources = FileResources::<F> {
                symbols: &mut worker_group.dictionary,
                paths: ctx.paths,
                absent: absent_id,
                source: ctx.source_bytes,
                facts: None,
                file_words: None,
            };
            self.eval_and_consume(
                &spec,
                partials,
                &mut worker_group.buffers,
                &mut inputs,
                &mut resources,
                after,
            )
        };
        worker_group.file_word_cache = word_cache_cell.into_inner();
        result.map_err(|fault| match refusal_cell.into_inner() {
            Some(typed) if matches!(fault, OperatorFault::Fill(_)) => typed,
            _ => FileRefusal::Operator(fault),
        })
    }

    /// Appends any catalog partial reads from `cache` for relations in `demanded` that are not yet
    /// present in `partials`, returning `Presence::Present` if at least one was added.
    fn collect_demanded_partials<S>(
        cache: &FileFactCache<S>,
        demanded: &[Relation],
        partials: &mut Vec<PartialRead>,
    ) -> Presence
    where
        S: Tables,
    {
        if usize::from(cache.partials_len()) == 0_usize {
            return Presence::Absent;
        }
        let mut added = Presence::Absent;
        for &rel in demanded {
            if cache.extend_partials_for(rel, partials) == Presence::Present {
                added = Presence::Present;
            }
        }
        added
    }

    /// Evaluates `spec.node` directly or inside `with_restricted_frame` + `restrict_uncertain`,
    /// invoking `after` while the resulting table is live in `buffers`.
    fn eval_and_consume<S, F, T>(
        &self,
        spec: &EvalNodeSpec<'_, S>,
        partials: &mut Vec<PartialRead>,
        buffers: &mut FileBuffers<S>,
        inputs: &mut FileInputs<'_, '_, S, F>,
        resources: &mut FileResources<'_, '_, F>,
        after: impl FnOnce(&mut FileBuffers<S>, &Dictionary, &[PartialRead]) -> T,
    ) -> Result<T, OperatorFault>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        let mut active_incomplete: Vec<IncompleteRead> = if spec.incomplete.is_empty() {
            self.completeness
                .runner()
                .run(spec.plan, spec.node, buffers, inputs, resources)?;
            let demanded = inputs.take_demanded_catalog();
            if Self::collect_demanded_partials(spec.cache, &demanded, partials) == Presence::Present
            {
                let late = self.build_incomplete_reads(
                    spec.plan,
                    spec.node,
                    spec.ctx.catalog,
                    spec.ctx.file,
                    spec.ctx.syntax_rejected,
                    partials,
                );
                if late.is_empty() {
                    return Ok(after(buffers, resources.symbols, partials));
                }
                ryo_operators::run::service::clear_file_memo(buffers);
                late
            } else {
                return Ok(after(buffers, resources.symbols, partials));
            }
        } else {
            spec.incomplete.to_vec()
        };

        let mut after_opt = Some(after);
        loop {
            let run_out = self.run_restricted(
                &RestrictedRun {
                    plan: spec.plan,
                    node: spec.node,
                    incomplete: &active_incomplete,
                },
                partials,
                buffers,
                inputs,
                resources,
                |bufs, syms, current_partials, demanded_inputs| {
                    let demanded = demanded_inputs.take_demanded_catalog();
                    if Self::collect_demanded_partials(spec.cache, &demanded, current_partials)
                        == Presence::Present
                    {
                        None
                    } else {
                        after_opt
                            .take()
                            .map(|finish| finish(bufs, syms, current_partials))
                    }
                },
            )?;
            if let Some(value) = run_out {
                return Ok(value);
            }
            active_incomplete = self.build_incomplete_reads(
                spec.plan,
                spec.node,
                spec.ctx.catalog,
                spec.ctx.file,
                spec.ctx.syntax_rejected,
                partials,
            );
        }
    }

    /// Runs `restrict_uncertain`, `self.completeness.runner().run`, and `after` inside `with_restricted_frame`.
    fn run_restricted<S, F, T>(
        &self,
        run: &RestrictedRun<'_>,
        partials: &mut Vec<PartialRead>,
        buffers: &mut FileBuffers<S>,
        inputs: &mut FileInputs<'_, '_, S, F>,
        resources: &mut FileResources<'_, '_, F>,
        after: impl FnOnce(
            &mut FileBuffers<S>,
            &Dictionary,
            &mut Vec<PartialRead>,
            &FileInputs<'_, '_, S, F>,
        ) -> T,
    ) -> Result<T, OperatorFault>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        // Note: `with_restricted_frame` runs synchronously inside this method.
        let completeness = &self.completeness;
        ryo_operators::run::service::with_restricted_frame(buffers, |bufs| {
            let res = completeness
                .restrict_uncertain(run.plan, run.node, run.incomplete, bufs, inputs, resources)
                .and_then(|()| {
                    completeness
                        .runner()
                        .run(run.plan, run.node, bufs, inputs, resources)
                })
                .map(|()| after(bufs, resources.symbols, partials, inputs));
            ryo_operators::run::service::request_ended(bufs);
            res
        })
    }

    /// Evaluates one split cut crossing step and returns its materialized table and row count.
    ///
    /// # Errors
    ///
    /// Propagates any [`FileRefusal`] from operator or lazy-fill execution.
    pub(crate) fn evaluate_cut_step<S, F>(
        &self,
        req: &NodeRunRequest<'_, S>,
        partials: &mut Vec<PartialRead>,
        worker_group: &mut GroupWorkerState<S>,
        lent: &mut Option<LentFile<'_, F>>,
    ) -> Result<Option<MaterializedCut<S::Table>>, FileRefusal>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        let node = req.node;
        if partials.is_empty() && req.ctx.syntax_rejected == Presence::Absent {
            match ryo_operators::run::service::table(&worker_group.buffers, node) {
                NodeTable::Empty => return Ok(None),
                NodeTable::Materialized(table) => {
                    let rows = table_row_count(&mut worker_group.buffers, &table);
                    return Ok(Some(MaterializedCut { table, rows }));
                }
                NodeTable::Absent => {}
            }
        }
        self.run_node_with_optional_restriction(req, partials, worker_group, lent, |bufs, _, _| {
            match ryo_operators::run::service::table(bufs, node) {
                NodeTable::Materialized(table) => {
                    let rows = table_row_count(bufs, &table);
                    Some(MaterializedCut { table, rows })
                }
                NodeTable::Absent | NodeTable::Empty => None,
            }
        })
    }

    /// Evaluates and publishes one file-local emit node into a [`RuleAnswer`].
    ///
    /// # Errors
    ///
    /// Propagates any [`FileRefusal`] from operator or lazy-fill execution.
    pub(crate) fn evaluate_local_emit<S, F>(
        &self,
        mut req: LocalEmitRequest<'_, S>,
        worker_group: &mut GroupWorkerState<S>,
        lent: &mut Option<LentFile<'_, F>>,
        place_span: impl FnMut(ByteSpan) -> AnswerPlace,
    ) -> Result<RuleAnswer<S>, FileRefusal>
    where
        S: Tables,
        Runner: Run<S>,
        F: FactAccess,
    {
        let answer_words = worker_group.answer_words.clone();
        let mut partials = core::mem::take(&mut req.partials);
        let run_req = NodeRunRequest {
            plan: req.plan,
            node: req.emit_desc.node,
            ctx: req.ctx,
        };
        let eval = self;
        self.run_node_with_optional_restriction(
            &run_req,
            &mut partials,
            worker_group,
            lent,
            |bufs, dict, active_partials| {
                eval.publish_local_emit(
                    LocalEmitRequest {
                        partials: active_partials.to_vec(),
                        ..req
                    },
                    bufs,
                    dict,
                    &answer_words,
                    place_span,
                )
            },
        )
    }

    /// Report a missing or empty emit table on the active location span.
    pub(super) fn emit_table<T>(&self, table: NodeTable<T>) -> Option<T> {
        match table {
            NodeTable::Materialized(value) => Some(value),
            NodeTable::Absent | NodeTable::Empty => {
                self.instruments
                    .outcome(ScanPoint::RuleLocate.into(), ScanOutcome::NoTable.into());
                None
            }
        }
    }

    /// Publishes one evaluated file-local emit node into a [`RuleAnswer`].
    fn publish_local_emit<S>(
        &self,
        req: LocalEmitRequest<'_, S>,
        buffers: &mut FileBuffers<S>,
        dictionary: &Dictionary,
        answer_words: &AnswerWords,
        place_span: impl FnMut(ByteSpan) -> AnswerPlace,
    ) -> RuleAnswer<S>
    where
        S: Tables,
    {
        let loc_start = self.instruments.enter(ScanPoint::RuleLocate.into());
        let shape = ryo_operators::prepare::service::shape(req.plan, req.emit_desc.node);
        let table_handle = ryo_operators::run::service::table(buffers, req.emit_desc.node);
        let published = match self.emit_table(table_handle) {
            None => Ok(None),
            Some(table) => {
                let places = locate_answer_rows(buffers, &table, shape, req.ctx.tree, place_span);
                AnswerTable::<S>::publish(
                    PublishAnswers {
                        words: answer_words,
                        buffers,
                        plan: req.plan,
                        emit: AnswerEmit {
                            bound: req.emit_desc,
                            rows: req.rows,
                            admitted: AdmittedFiles::Every,
                            origin: NodeOrigin::File(req.ctx.file),
                        },
                        absent: req.ctx.group.absent,
                        source: dictionary,
                        paths: req.ctx.paths,
                    },
                    |rn| {
                        let idx = usize::try_from(u32::from(rn)).unwrap_or(usize::MAX);
                        let place = match places.get(idx) {
                            Some(&entry) => entry,
                            None => AnswerPlace {
                                line: Line::from(0_u32),
                                column: LineColumn::from(0_u32),
                            },
                        };
                        Ok(place)
                    },
                )
                .map(Some)
            }
        };
        self.instruments.leave(loc_start, &[]);
        match published {
            Ok(Some(ans)) if usize::from(ans.rows()) > 0_usize => RuleAnswer::Rows {
                rows: ans,
                words: answer_words.clone(),
                partial: req.partials,
            },
            Ok(_) => RuleAnswer::Empty {
                partial: req.partials,
            },
            Err(refusal) => RuleAnswer::Refused(refusal),
        }
    }
}
