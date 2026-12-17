//! Constructed [`RuleEvalService`] owning operator evaluation, restricted-frame execution,
//! incomplete-read propagation, column-based row location, and file-local emit publication.
use super::interface::RuleEvalServicePort;
use super::types::{LentFile, LocalEmitRequest, MaterializedCut, NodeEvalContext};
use crate::answers::interface::AnswersSessionServicePort as _;
use crate::answers::types::AdmittedFiles;
use crate::answers::types::AnswerEmit;
use crate::answers::types::AnswerPlace;
use crate::answers::types::AnswerPlaces;
use crate::answers::types::AnswerWords;
use crate::answers::types::NodeOrigin;
use crate::answers::types::PublishAnswers;
use crate::completeness::interface::{RestrictionServicePort as _, SessionServicePort as _};
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_table::table::types::Count;

use crate::completeness::types::{IncompleteRead, IncompleteScope};
use crate::scan::concepts::catalog_snapshot::types::CapturedName;
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::crossing_origins::service as crossing_origins;
use crate::scan::concepts::file_inputs::interface::{
    FileInputsServicePort, FilePlanServicePort as _,
};
use crate::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, FileResources, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::concepts::screening_pass::types::LentWalk;
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::types::AbsentWord;
use crate::scan::types::PartialRead;
use crate::scan::types::RuleAnswer;
use crate::scan::types::{FileBytes, ScanOutcome, ScanPoint};
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;

use crate::answers::interface::AnswersServicePort;
use crate::completeness::interface::CompletenessServicePort;
use ryo_operators::file_resources::interface::FileResourcesServicePort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::steps::types::PlanNodeId;
use ryo_relations::catalog::types::{Relation, RowScope, TreeReading};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;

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
    if CatalogView::from((catalog, relation)).scope == RowScope::Project {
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
pub(crate) fn locate_answer_rows<S, Exec: RunServicePort<S>>(
    buffers: &mut Exec,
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
pub(crate) struct RuleEvalService<Answers, Policy, Op, I, W> {
    /// Word operations used for catalog and renderer data.
    pub(super) catalog_words: W,
    /// Publication selected by the caller.
    pub(super) answers: Answers,
    /// Absence policy.
    pub(super) classifier: Policy,
    /// Operator vocabulary for this execution.
    operators: Op,
    /// Measuring adapter.
    instruments: I,
}

impl<Answers, Policy, Op, I, W: FileInputsServicePort> Debug
    for RuleEvalService<Answers, Policy, Op, I, W>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleEvalService))
            .finish_non_exhaustive()
    }
}

impl<Answers, Policy, Op, I, W: FileInputsServicePort> RuleEvalService<Answers, Policy, Op, I, W>
where
    Policy: CompletenessServicePort,
    Answers: AnswersServicePort,
    Op: OperatorCatalog,
    I: Instruments,
{
    /// Constructs a [`RuleEvalService`] with the selected completeness policy and instruments.
    #[must_use = "Store RuleEvalService inside RuleDispatchService."]
    pub(crate) fn new(
        answers: Answers,
        classifier: Policy,
        operators: Op,
        catalog_words: W,
        instruments: I,
    ) -> Self {
        Self {
            catalog_words,
            answers,
            classifier,
            operators,
            instruments,
        }
    }

    /// Builds [`IncompleteRead`] entries for every partial or syntax-incomplete input reaching `root`.
    #[must_use = "Use the incomplete reads to decide whether to restrict the operator frame."]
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
            for &src in ryo_operators::prepare::types::PreparedNode::from((plan, node_id)).inputs {
                stack.push(src);
            }
            for source in ryo_operators::prepare::types::PreparedNode::from((plan, node_id)).sources
            {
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
                        let rel_name = CapturedName::from((catalog, *relation)).0;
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
                        let rel_name = CapturedName::from((catalog, *relation)).0;
                        if partial_catalog.contains(relation)
                            || rel_name
                                .as_ref()
                                .is_some_and(|name| partial_names.contains(name))
                        {
                            let scope = catalog_scope(catalog, *relation, file);
                            push_incomplete(&mut seen_out, &mut out, node_id, scope);
                        }
                        if syntax_rejected == Presence::Present
                            && CatalogView::from((catalog, *relation)).tree_reading
                                != TreeReading::Filled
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
                        let call =
                            ryo_operators::prepare::types::PreparedNode::from((plan, node_id)).call;
                        if !partial_names.is_empty()
                            && self.operators.name(call) == OperatorName::Base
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
        &self,
        cache: &FileFactCache<S>,
        demanded: &[Relation],
        partials: &mut Vec<PartialRead>,
    ) -> Presence
    where
        S: Tables,
    {
        if usize::from(Count::from(cache)) == 0_usize {
            return Presence::Absent;
        }
        let mut added = Presence::Absent;
        for &rel in demanded {
            if self.catalog_words.extend_partials_for(cache, rel, partials) == Presence::Present {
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
    fn publish_local_emit<S, Exec: RunServicePort<S>>(
        &self,
        req: LocalEmitRequest<'_>,
        ctx: &NodeEvalContext<'_, S>,
        buffers: &mut Exec,
        dictionary: &Dictionary,
        answer_words: &AnswerWords,
        place_span: impl FnMut(ByteSpan) -> AnswerPlace,
    ) -> RuleAnswer<S>
    where
        S: Tables,
    {
        let loc_start = self.instruments.enter(ScanPoint::RuleLocate.into());
        let plan = ryo_programs::bind::types::BoundPlanView::from((&ctx.group.bound)).0;
        let shape =
            ryo_operators::prepare::types::PreparedNode::from((plan, req.emit_desc.node)).shape;
        let table_handle = buffers.table(req.emit_desc.node);
        let published = match self.emit_table(table_handle) {
            None => Ok(None),
            Some(table) => {
                let places = locate_answer_rows(buffers, &table, shape, ctx.tree, place_span);
                Answers::Session::<'_, S, _, _>::from((&self.answers, buffers, dictionary))
                    .publish(PublishAnswers {
                        words: answer_words,
                        places: AnswerPlaces::Indexed(&places),
                        plan,
                        emit: AnswerEmit {
                            bound: req.emit_desc,
                            rows: req.rows,
                            admitted: AdmittedFiles::Every,
                            origin: NodeOrigin::File(ctx.file),
                        },
                        absent: ctx.group.absent,
                        paths: ctx.paths,
                    })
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
pub(crate) struct NodeExecutionService<
    'a,
    'f,
    Answers,
    Policy,
    Op,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    W,
    Exec: RunServicePort<S>,
> {
    /// Shared execution and profiling services.
    pub(super) eval: &'a RuleEvalService<Answers, Policy, Op, I, W>,
    /// Active rule's input views.
    pub(super) ctx: &'a NodeEvalContext<'a, S>,
    /// Worker buffers and dictionary.
    pub(super) worker_group: &'a mut GroupWorkerState<S, Exec>,
    /// Provider loan for lazy fills.
    pub(super) lent: &'a mut Option<LentFile<'f, F>>,
    /// Worker locator for published spans.
    pub(super) locate: &'a mut Loc,
}

impl<Answers, Policy, Op, S, F, Loc, I, W: FileInputsServicePort, Exec: RunServicePort<S>>
    NodeExecutionService<'_, '_, Answers, Policy, Op, S, F, Loc, I, W, Exec>
where
    S: Tables,
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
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
    fn run_node_with_optional_restriction<Finish: NodeCompletion<S, Loc>>(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
        after: Finish,
    ) -> Result<Finish::Output, FileRefusal> {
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
            kind_words: ctx.group.kind_words.as_ref(),
            field_words: FieldWords::Fixed(ctx.group.fixed_field_words.as_ref()),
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

impl<Answers, Policy, Op, S, F, Loc, I, W: FileInputsServicePort, Exec: RunServicePort<S>>
    RuleEvalServicePort<S>
    for NodeExecutionService<'_, '_, Answers, Policy, Op, S, F, Loc, I, W, Exec>
where
    S: Tables,
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
{
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<Option<MaterializedCut<S::Table>>, FileRefusal> {
        if partials.is_empty() && self.ctx.syntax_rejected == Presence::Absent {
            match self.worker_group.buffers.table(node) {
                NodeTable::Empty => return Ok(None),
                NodeTable::Materialized(table) => {
                    let rows =
                        crossing_origins::table_row_count(&mut self.worker_group.buffers, &table);
                    return Ok(Some(MaterializedCut { table, rows }));
                }
                NodeTable::Absent => {}
            }
        }
        self.run_node_with_optional_restriction(node, partials, CutCompletion(node))
    }

    fn evaluate_local_emit(
        self,
        mut request: LocalEmitRequest<'_>,
    ) -> Result<RuleAnswer<S>, FileRefusal> {
        let answer_words = self.worker_group.answer_words.clone();
        let mut partials = core::mem::take(&mut request.partials);
        let ready = LocalCompletion {
            eval: self.eval,
            ctx: self.ctx,
            answer_words,
            request,
        };
        self.run_node_with_optional_restriction(ready.request.emit_desc.node, &mut partials, ready)
    }
}

/// The live operator frame owns both views of the same provider loan and
/// consumes the result before the restricted buffers go out of scope.
struct NodeFrameService<
    'a,
    'f,
    Answers,
    Policy,
    Op,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    Finish,
    W,
    Exec: RunServicePort<S>,
> {
    /// Shared operator and completeness services.
    eval: &'a RuleEvalService<Answers, Policy, Op, I, W>,
    /// File-local operator memo and table storage.
    buffers: &'a mut Exec,
    /// Current file's plan inputs.
    inputs: FileInputs<'a, 'f, S, F>,
    /// Render resources borrowing the same facts as the inputs.
    resources: FileResources<'a, 'f, F>,
    /// Worker span locator.
    locate: &'a mut Loc,
    /// Cut materialization or local publication.
    after: Finish,
}

impl<Answers, Policy, Op, S, F, Loc, I, Finish, W: FileInputsServicePort, Exec: RunServicePort<S>>
    NodeFrameService<'_, '_, Answers, Policy, Op, S, F, Loc, I, Finish, W, Exec>
where
    S: Tables,
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    F: FactAccess,
    I: Instruments,
{
    /// Retry after a newly demanded partial read. Consume the result exactly once
    /// in the first frame whose coverage is stable.
    fn execute(
        self,
        node: PlanNodeId,
        syntax_rejected: Presence,
        partials: &mut Vec<PartialRead>,
    ) -> Result<Finish::Output, OperatorFault>
    where
        Finish: NodeCompletion<S, Loc>,
    {
        let Self {
            eval,
            buffers,
            inputs,
            resources,
            locate,
            after,
        } = self;
        let plan = ryo_programs::bind::types::BoundPlanView::from((inputs.bound)).0;
        let catalog = inputs.catalog;
        let file = inputs.file;
        let cache = inputs.cache;
        let mut inputs = W::Plan::from((&eval.catalog_words, inputs));
        let mut resources = W::Resources::from((&eval.catalog_words, resources));
        let incomplete_reads = |reads: &[PartialRead]| {
            eval.build_incomplete_reads(plan, node, catalog, file, syntax_rejected, reads)
        };

        let mut incomplete = incomplete_reads(partials);
        if incomplete.is_empty() {
            Policy::Restriction::<'_, S, _, _, _, _>::from((
                &eval.classifier,
                &mut *buffers,
                &eval.operators,
                &mut inputs,
                &mut resources,
            ))
            .session()
            .run(plan, node)?;
            let demanded = inputs.take_demanded_catalog();
            if eval.collect_demanded_partials(cache, &demanded, partials) == Presence::Present {
                incomplete = incomplete_reads(partials);
            }
            if incomplete.is_empty() {
                return Ok(after.finish(buffers, resources.words(), partials, locate));
            }
            buffers.clear_file_memo();
        }

        loop {
            let mut active = buffers.restricted_frame();
            let result = {
                let mut frame = Policy::Restriction::<'_, S, _, _, _, _>::from((
                    &eval.classifier,
                    &mut active,
                    &eval.operators,
                    &mut inputs,
                    &mut resources,
                ));
                frame
                    .restrict_uncertain(plan, node, &incomplete)
                    .and_then(|()| frame.session().run(plan, node))
            };
            if let Err(fault) = result {
                active.request_ended();
                return Err(fault);
            }
            let demanded = inputs.take_demanded_catalog();
            if eval.collect_demanded_partials(cache, &demanded, partials) == Presence::Absent {
                let output = after.finish(&mut active, resources.words(), partials, locate);
                active.request_ended();
                return Ok(output);
            }
            active.request_ended();
            incomplete = incomplete_reads(partials);
        }
    }
}

/// Consume a stable result while its frame is still live. Restricted and normal
/// frames have distinct types and own the very same store in turn.
trait NodeCompletion<S: Tables, Loc> {
    type Output;
    fn finish(
        self,
        frame: &mut impl RunServicePort<S>,
        words: &Dictionary,
        partials: &[PartialRead],
        locate: &mut Loc,
    ) -> Self::Output;
}

struct CutCompletion(PlanNodeId);

impl<S: Tables, Loc> NodeCompletion<S, Loc> for CutCompletion {
    type Output = Option<MaterializedCut<S::Table>>;
    fn finish(
        self,
        frame: &mut impl RunServicePort<S>,
        _: &Dictionary,
        _: &[PartialRead],
        _: &mut Loc,
    ) -> Self::Output {
        match frame.table(self.0) {
            NodeTable::Materialized(table) => {
                let rows = crossing_origins::table_row_count(frame, &table);
                Some(MaterializedCut { table, rows })
            }
            NodeTable::Absent | NodeTable::Empty => None,
        }
    }
}

struct LocalCompletion<'a, 'r, Answers, Policy, Op, I, W, S: Tables> {
    eval: &'a RuleEvalService<Answers, Policy, Op, I, W>,
    ctx: &'a NodeEvalContext<'a, S>,
    answer_words: AnswerWords,
    request: LocalEmitRequest<'r>,
}

impl<
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    I: Instruments,
    W: FileInputsServicePort,
    S: Tables,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
> NodeCompletion<S, Loc> for LocalCompletion<'_, '_, Answers, Policy, Op, I, W, S>
{
    type Output = RuleAnswer<S>;
    fn finish(
        self,
        frame: &mut impl RunServicePort<S>,
        words: &Dictionary,
        partials: &[PartialRead],
        locate: &mut Loc,
    ) -> Self::Output {
        self.eval.publish_local_emit(
            LocalEmitRequest {
                partials: partials.to_vec(),
                ..self.request
            },
            self.ctx,
            frame,
            words,
            &self.answer_words,
            |span| locate(span, self.ctx.source_bytes),
        )
    }
}
