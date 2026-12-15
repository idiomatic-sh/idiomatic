//! Constructed [`RuleEvalService`] owning operator evaluation, restricted-frame execution,
//! incomplete-read propagation, column-based row location, and file-local emit publication.
use super::interface::{NodeExecutionServicePort, RuleEvalServicePort};
use super::types::{
    LentFile, LocalEmitRequest, LocationColumnSpec, MaterializedCut, NodeEvalContext,
};
use crate::completeness::service::RestrictedFrame;
use crate::completeness::types::{CompletenessParts, IncompleteRead, IncompleteScope};
use crate::scan::concepts::answers::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerWords, NodeOrigin,
    PublishAnswers,
};
use crate::scan::concepts::crossing_origins::service as crossing_origins;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::service::CatalogWords;
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, FileResources, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer};
use crate::scan::concepts::screening_pass::types::LentWalk;
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, ScanOutcome, ScanPoint};
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_operators::OperatorCatalog;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::{
    BoundSource, FieldWords, FileBuffers, NodeTable, OperatorFault, OperatorName, PlanNodeId,
    PreparedProgram, Run,
};
use ryo_relations::catalog::types::{Relation, RowScope, TreeReading};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, CellKind, Offset, Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{Element, FileColumns, FileSummary, Presence};
use std::cell::RefCell;

impl<'a, F> LentFile<'a, F>
where
    F: FactAccess,
{
    /// Re-borrows this lent file as a [`LentWalk`] for `ScreeningPassServicePort::pass`.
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

/// Locates every row of `table` by reading its first valid `Span` or `Node` column through column
/// cursors (`reader.column(col).at(row)`), incurring zero scalar `owned_cell` crossings.
#[must_use = "Pass the located AnswerPlace slice into AnswerTable::publish."]
pub(super) fn locate_answer_rows<S>(
    buffers: &mut FileBuffers<S>,
    table: &S::Table,
    shape: &Shape,
    tree: &FileColumns,
    mut place_span: impl FnMut(ByteSpan) -> AnswerPlace,
) -> Vec<AnswerPlace>
where
    S: Tables,
{
    let columns = Shape::as_ref(shape);
    let reader = buffers.as_ref().read(table);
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
    let elem_count = usize::from(FileSummary::from(tree).elements);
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
                        .then(|| Element::from((tree, Position::from(pos))).span)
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

/// Constructed sub-service owning the completeness service and measuring adapter for per-rule evaluation.
pub(super) struct RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup> {
    /// Word operations used for catalog and renderer data.
    pub(super) catalog_words: CatalogWords<D, Tab, Lookup>,
    /// Independently selected runner, operator catalog and absence classifier.
    pub(super) completeness: CompletenessParts<Runner, Policy, Op>,
    /// Measuring adapter.
    instruments: I,
}

impl<Runner, Policy, Op, I, D, Tab, Lookup> Debug
    for RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleEvalService))
            .finish_non_exhaustive()
    }
}

impl<Runner, Policy, Op, I, D, Tab, Lookup> RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>
where
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    /// Constructs a [`RuleEvalService`] with the selected completeness policy and instruments.
    #[must_use = "Store RuleEvalService inside RuleDispatchService."]
    pub(super) fn new(
        completeness: CompletenessParts<Runner, Policy, Op>,
        dictionaries: D,
        table: Tab,
        lookup: Lookup,
        instruments: I,
    ) -> Self {
        Self {
            catalog_words: CatalogWords::new(dictionaries, table, lookup),
            completeness,
            instruments,
        }
    }

    /// Builds [`IncompleteRead`] entries for every partial or syntax-incomplete input reaching `root`.
    #[must_use = "Use the incomplete reads to decide whether to restrict the operator frame."]
    pub(super) fn build_incomplete_reads(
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
                            && self.completeness.operators.name(call) == OperatorName::Base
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
        req: LocalEmitRequest<'_>,
        ctx: &NodeEvalContext<'_, S>,
        buffers: &mut FileBuffers<S>,
        dictionary: &Dictionary,
        answer_words: &AnswerWords,
        place_span: impl FnMut(ByteSpan) -> AnswerPlace,
    ) -> RuleAnswer<S>
    where
        S: Tables,
    {
        let loc_start = self.instruments.enter(ScanPoint::RuleLocate.into());
        let plan = ryo_programs::bound_plan(&ctx.group.bound);
        let shape = ryo_operators::prepare::service::shape(plan, req.emit_desc.node);
        let table_handle = ryo_operators::run::service::table(buffers, req.emit_desc.node);
        let published = match self.emit_table(table_handle) {
            None => Ok(None),
            Some(table) => {
                let places = locate_answer_rows(buffers, &table, shape, ctx.tree, place_span);
                AnswerTable::<S>::publish(
                    PublishAnswers {
                        words: answer_words,
                        buffers,
                        plan,
                        emit: AnswerEmit {
                            bound: req.emit_desc,
                            rows: req.rows,
                            admitted: AdmittedFiles::Every,
                            origin: NodeOrigin::File(ctx.file),
                        },
                        absent: ctx.group.absent,
                        source: dictionary,
                        paths: ctx.paths,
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

/// Short-lived exclusive access to the current node's execution resources.
pub(super) struct NodeExecutionService<
    'a,
    'f,
    Runner,
    Policy,
    Op,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    D,
    Tab,
    Lookup,
> {
    /// Shared execution and profiling services.
    pub(super) eval: &'a RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>,
    /// Active rule's input views.
    pub(super) ctx: &'a NodeEvalContext<'a, S>,
    /// Worker buffers and dictionary.
    pub(super) worker_group: &'a mut GroupWorkerState<S>,
    /// Provider loan for lazy fills.
    pub(super) lent: &'a mut Option<LentFile<'f, F>>,
    /// Worker locator for published spans.
    pub(super) locate: &'a mut Loc,
}

impl<Runner, Policy, Op, S, F, Loc, I, D, Tab, Lookup>
    NodeExecutionService<'_, '_, Runner, Policy, Op, S, F, Loc, I, D, Tab, Lookup>
where
    S: Tables,
    Runner: Run<S>,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    /// Evaluates `node` directly when `incomplete` is empty, or inside `with_restricted_frame` +
    /// `restrict_uncertain` otherwise, executing `after` while the active frame's result is still live.
    ///
    /// If a lazy fill records a new partial read during an initially unrestricted run, re-evaluates
    /// inside `with_restricted_frame` + `restrict_uncertain` so uncertain rows are still withheld.
    ///
    /// # Errors
    ///
    /// Preserves typed [`FileRefusal`] from fill/provider failures, or wraps other [`OperatorFault`]s.
    fn run_node_with_optional_restriction<T>(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
        after: impl FnOnce(&mut FileBuffers<S>, &Dictionary, &[PartialRead], &mut Loc) -> T,
    ) -> Result<T, FileRefusal> {
        let Self {
            eval,
            ctx,
            worker_group,
            lent,
            locate,
        } = self;
        let absent_id = match ctx.group.absent {
            AbsentWord::Known(id) => id,
            AbsentWord::Missing => TextId::from(0_u32),
        };
        let word_cache_cell = RefCell::new(std::mem::take(&mut worker_group.file_word_cache));
        let refusal_cell = RefCell::new(None);
        // Keep the provider borrows alive until both plan inputs and render resources are done.
        let loan = lent.as_mut().map(|file| {
            (
                RefCell::new(&mut *file.facts),
                RefCell::new(&mut *file.fact_words),
            )
        });
        let provider = loan.as_ref().map(|(facts, file_words)| LentProvider {
            facts,
            file_words,
            language: ctx.language_name,
            bounds: ctx.bounds,
            reserved: &worker_group.reserved,
            word_cache: &word_cache_cell,
        });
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
        let inputs = FileInputs {
            catalog_words: &eval.catalog_words,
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
            cache: &worker_group.fact_cache,
            provider,
            hosted: ctx.hosted,
            binding_hosted: ctx.binding_hosted,
            named_tables: ctx.named_tables,
            named_errors: ctx.named_errors,
            project_tables: ctx.project_tables,
            run_words_view: RunWordsView::Frozen(&ctx.group.dictionary),
            lazy_buffers: None,
            refusal_out: Some(&refusal_cell),
            walk: ctx.walk,
            file_language: ctx.file_language,
            demanded_catalog: RefCell::new(Vec::new()),
        };
        let resources = FileResources {
            dictionaries: &eval.catalog_words.relations.dictionaries,
            symbols: &mut worker_group.dictionary,
            paths: ctx.paths,
            absent: absent_id,
            source: ctx.source_bytes,
            facts: loan.as_ref().map(|(facts, _)| facts),
            file_words: loan.as_ref().map(|(_, words)| words),
        };
        let frame = NodeFrameService {
            eval,
            buffers: &mut worker_group.buffers,
            inputs,
            resources,
            locate,
            after,
        };
        let result = frame.execute(node, ctx.syntax_rejected, partials);
        worker_group.file_word_cache = word_cache_cell.into_inner();
        result.map_err(|fault| match refusal_cell.into_inner() {
            Some(typed) if matches!(fault, OperatorFault::Fill(_)) => typed,
            _ => FileRefusal::Operator(fault),
        })
    }
}

impl<Runner, Policy, Op, S, F, Loc, I, D, Tab, Lookup> NodeExecutionServicePort<S>
    for NodeExecutionService<'_, '_, Runner, Policy, Op, S, F, Loc, I, D, Tab, Lookup>
where
    S: Tables,
    Runner: Run<S>,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<Option<MaterializedCut<S::Table>>, FileRefusal> {
        if partials.is_empty() && self.ctx.syntax_rejected == Presence::Absent {
            match ryo_operators::run::service::table(&self.worker_group.buffers, node) {
                NodeTable::Empty => return Ok(None),
                NodeTable::Materialized(table) => {
                    let rows =
                        crossing_origins::table_row_count(&mut self.worker_group.buffers, &table);
                    return Ok(Some(MaterializedCut { table, rows }));
                }
                NodeTable::Absent => {}
            }
        }
        self.run_node_with_optional_restriction(node, partials, |bufs, _, _, _| {
            match ryo_operators::run::service::table(bufs, node) {
                NodeTable::Materialized(table) => {
                    let rows = crossing_origins::table_row_count(bufs, &table);
                    Some(MaterializedCut { table, rows })
                }
                NodeTable::Absent | NodeTable::Empty => None,
            }
        })
    }

    fn evaluate_local_emit(
        self,
        mut request: LocalEmitRequest<'_>,
    ) -> Result<RuleAnswer<S>, FileRefusal> {
        let answer_words = self.worker_group.answer_words.clone();
        let mut partials = core::mem::take(&mut request.partials);
        let eval = self.eval;
        let ctx = self.ctx;
        self.run_node_with_optional_restriction(
            request.emit_desc.node,
            &mut partials,
            |bufs, dict, active_partials, locate| {
                eval.publish_local_emit(
                    LocalEmitRequest {
                        partials: active_partials.to_vec(),
                        ..request
                    },
                    ctx,
                    bufs,
                    dict,
                    &answer_words,
                    |span| locate(span, ctx.source_bytes),
                )
            },
        )
    }
}

/// The live operator frame owns both views of the same provider loan and
/// consumes the result before the restricted buffers go out of scope.
struct NodeFrameService<
    'a,
    'f,
    Runner,
    Policy,
    Op,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    Finish,
    D,
    Tab,
    Lookup,
> {
    /// Shared operator and completeness services.
    eval: &'a RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>,
    /// File-local operator memo and table storage.
    buffers: &'a mut FileBuffers<S>,
    /// Current file's plan inputs.
    inputs: FileInputs<'a, 'f, S, F, CatalogWords<D, Tab, Lookup>>,
    /// Render resources borrowing the same facts as the inputs.
    resources: FileResources<'a, 'f, F, D>,
    /// Worker span locator.
    locate: &'a mut Loc,
    /// Cut materialization or local publication.
    after: Finish,
}

impl<Runner, Policy, Op, S, F, Loc, I, Finish, D, Tab, Lookup>
    NodeFrameService<'_, '_, Runner, Policy, Op, S, F, Loc, I, Finish, D, Tab, Lookup>
where
    S: Tables,
    Runner: Run<S>,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    F: FactAccess,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    /// Retry after a newly demanded partial read. Consume the result exactly once
    /// in the first frame whose coverage is stable.
    fn execute<T>(
        self,
        node: PlanNodeId,
        syntax_rejected: Presence,
        partials: &mut Vec<PartialRead>,
    ) -> Result<T, OperatorFault>
    where
        Finish: FnOnce(&mut FileBuffers<S>, &Dictionary, &[PartialRead], &mut Loc) -> T,
    {
        let Self {
            eval,
            buffers,
            mut inputs,
            mut resources,
            locate,
            after,
        } = self;
        let plan = ryo_programs::bound_plan(inputs.bound);
        let catalog = inputs.catalog;
        let file = inputs.file;
        let cache = inputs.cache;
        let incomplete_reads = |reads: &[PartialRead]| {
            eval.build_incomplete_reads(plan, node, catalog, file, syntax_rejected, reads)
        };
        let collect =
            RuleEvalService::<Runner, Policy, Op, I, D, Tab, Lookup>::collect_demanded_partials::<S>;
        let completeness = &eval.completeness;
        let mut incomplete = incomplete_reads(partials);
        if incomplete.is_empty() {
            completeness
                .runner
                .run(plan, node, buffers, &mut inputs, &mut resources)?;
            let demanded = inputs.take_demanded_catalog();
            if collect(cache, &demanded, partials) == Presence::Present {
                incomplete = incomplete_reads(partials);
            }
            if incomplete.is_empty() {
                return Ok(after(buffers, resources.symbols, partials, locate));
            }
            ryo_operators::run::service::clear_file_memo(buffers);
        }

        let mut finish = Some(after);
        loop {
            let output = ryo_operators::run::service::with_restricted_frame(buffers, |bufs| {
                let frame = RestrictedFrame {
                    runner: &completeness.runner,
                    classifier: &completeness.classifier,
                    operators: &completeness.operators,
                    buffers: bufs,
                    inputs: &mut inputs,
                    resources: &mut resources,
                };
                let result = frame
                    .restrict_uncertain(plan, node, &incomplete)
                    .and_then(|()| {
                        completeness
                            .runner
                            .run(plan, node, bufs, &mut inputs, &mut resources)
                    })
                    .map(|()| {
                        let demanded = inputs.take_demanded_catalog();
                        if collect(cache, &demanded, partials) == Presence::Present {
                            None
                        } else {
                            finish
                                .take()
                                .map(|consume| consume(bufs, resources.symbols, partials, locate))
                        }
                    });
                ryo_operators::run::service::request_ended(bufs);
                result
            })?;
            if let Some(value) = output {
                return Ok(value);
            }
            incomplete = incomplete_reads(partials);
        }
    }
}

impl<Runner, Policy, Op, S, I, D, Tab, Lookup> RuleEvalServicePort<S, I>
    for RuleEvalService<Runner, Policy, Op, I, D, Tab, Lookup>
where
    S: Tables,
    Runner: Run<S>,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
{
    type Prefix = <Runner as Run<S>>::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.completeness.runner.prefix()
    }
    /// Resolve a crossing key in this worker's dictionary.
    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup {
        self.catalog_words.relations.dictionaries.find(words, key)
    }
    /// Iterate direct and embedded children with this worker’s selected lookup.
    fn child_rows<'a>(
        &self,
        tree: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.catalog_words.lookup.child_rows(tree, parent)
    }
    type Worker<'a, 'f, F, Loc>
        = NodeExecutionService<'a, 'f, Runner, Policy, Op, S, F, Loc, I, D, Tab, Lookup>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        'f: 'a;
}
