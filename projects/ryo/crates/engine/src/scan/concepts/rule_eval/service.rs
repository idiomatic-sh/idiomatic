//! Constructed [`RuleEvalService`] owning operator evaluation, restricted-frame execution,
//! incomplete-read propagation, column-based row location, and file-local emit publication.
use super::interface::{NodeEvalServicePort, RuleEvalServicePort};
use super::types::{
    CutStep, LentFile, LentFileLoan, LocalEmitTarget, MaterializedCut, NodeEvalContext,
};
use crate::answers::interface::{AnswersServicePort, AnswersSessionServicePort as _};
use crate::answers::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerPlaces, AnswerWords, NodeOrigin,
    PublishAnswers,
};
use crate::completeness::interface::{
    CompletenessServicePort, RestrictionServicePort, SessionServicePort as _,
};
use crate::file_visit::types::GroupWorkerState;
use crate::scan::concepts::file_inputs::interface::{
    FileEvalSessionServicePort as _, FileInputsServicePort, FilePlanServicePort as _,
};
use crate::scan::concepts::file_inputs::types::{
    FileInputs, FileResources, LentProvider, ProviderLoan, RefusalSlot,
};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, PartialRead, RuleAnswer, ScanOutcome, ScanPoint};
use crate::screen::types::{Completeness, ParseRecovery, PositionWords, ProjectionCoverage};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::file_resources::interface::FileResourcesServicePort as _;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{NodeTable, TraversalFieldWords as FieldWords};
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_programs::bind::types::BoundPlanView;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Count, Offset, Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::types::{Element, FileColumns, FileSummary, Presence};
use std::cell::OnceCell;
#[cfg(test)]
use {
    crate::completeness::types::IncompleteRead,
    crate::scan::concepts::file_relations::types::CatalogSnapshot,
    ryo_operators::prepare::types::PreparedProgram, ryo_relations::cells::types::FileId,
};

mod incomplete;

/// Location column ordinal and cell kind inspected during row placement.
#[derive(Clone, Copy)]
struct LocationColumnSpec {
    /// Column kind (`Span` or `Node`).
    kind: CellKind,
    /// Physical column ordinal in the emit table.
    column: ColumnNumber,
}

/// Extracts all `Span` and `Node` location columns from `shape` in schema order.
fn location_columns(shape: &Shape) -> Vec<LocationColumnSpec> {
    Shape::as_ref(shape)
        .iter()
        .enumerate()
        .filter(|&(_, col)| matches!(col.kind, CellKind::Span | CellKind::Node))
        .map(|(idx, col)| LocationColumnSpec {
            kind: col.kind,
            column: ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
        })
        .collect()
}

/// Bit shift separating the packed span start offset from end offset in a `Span` cell word.
const SPAN_START_SHIFT: u32 = 32_u32;

/// Decodes one `Span` or `Node` table cell word into a [`ByteSpan`] inside `tree`.
fn cell_byte_span(
    kind: CellKind,
    word: CellWord,
    tree: &FileColumns,
    elem_count: Count,
) -> Option<ByteSpan> {
    let raw = u64::from(word);
    if raw == NULL_WORD {
        return None;
    }
    match kind {
        CellKind::Span => {
            let start = u32::try_from(raw >> SPAN_START_SHIFT).unwrap_or(u32::MAX);
            let end = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
            Some(ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            })
        }
        CellKind::Node => {
            let pos = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
            let pos_usize = usize::try_from(pos).unwrap_or(usize::MAX);
            (pos_usize < usize::from(elem_count))
                .then(|| Element::from((tree, Position::from(pos))).span)
        }
        CellKind::File | CellKind::Symbol | CellKind::Number | CellKind::Flag => None,
    }
}

/// Maps the active absent-word policy to a concrete fallback `TextId`.
fn absent_text_id(absent: AbsentWord) -> TextId {
    match absent {
        AbsentWord::Known(id) => id,
        AbsentWord::Missing => TextId::from(0_u32),
    }
}

impl<'a, S: Tables>
    From<(
        &'a NodeEvalContext<'a, S, S::Table>,
        &'a OnceCell<FileRefusal>,
    )> for FileInputs<'a, S>
{
    fn from(
        (ctx, refusal_cell): (
            &'a NodeEvalContext<'a, S, S::Table>,
            &'a OnceCell<FileRefusal>,
        ),
    ) -> Self {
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
        Self {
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
            position_words: PositionWords::NotProjected,
            kind_words: ctx.group.kind_words.as_ref(),
            field_words: FieldWords::Fixed(ctx.group.fixed_field_words.as_ref()),
            text_kinds: &ctx.group.text_kinds,
            bound: &ctx.group.bound,
            catalog: ctx.catalog,
            hosted: ctx.hosted,
            binding_hosted: ctx.binding_hosted,
            named_tables: ctx.named_tables,
            named_errors: ctx.named_errors,
            project_tables: ctx.project_tables,
            refusal_out: RefusalSlot::Capture(refusal_cell),
            walk: ctx.walk,
            file_language: ctx.file_language,
        }
    }
}

impl<'a, S: Tables> From<&'a NodeEvalContext<'a, S, S::Table>> for FileResources<'a> {
    fn from(ctx: &'a NodeEvalContext<'a, S, S::Table>) -> Self {
        Self {
            paths: ctx.paths,
            absent: absent_text_id(ctx.group.absent),
            source: ctx.source_bytes,
        }
    }
}

/// Recovers any typed provider fill refusal captured in `refusal_cell` before falling back to `Operator(fault)`.
fn map_eval_fault(fault: OperatorFault, refusal_cell: OnceCell<FileRefusal>) -> FileRefusal {
    match refusal_cell.into_inner() {
        Some(typed) if matches!(fault, OperatorFault::Fill(_)) => typed,
        _ => FileRefusal::Operator(fault),
    }
}

/// Runs `node` inside normal and restricted frames until demanded catalog coverage stabilizes,
/// then evaluates `on_finish` against the active stabilized runner and dictionary.
macro_rules! eval_node_frame {
    (
        $owner:expr,
        $ctx:expr,
        $buffers:expr,
        $fact_cache:expr,
        $dictionary:expr,
        $reserved:expr,
        $word_cache:expr,
        $lent:expr,
        $node:expr,
        $partials:expr,
        |$frame:ident, $words_dict:ident| $on_finish:expr
    ) => {{
        let refusal_cell = OnceCell::new();
        let provider = match $lent {
            LentFileLoan::Lent(file) => ProviderLoan::Lent(LentProvider {
                facts: &mut *file.facts,
                file_words: &mut *file.fact_words,
                language: $ctx.language_name,
                bounds: $ctx.bounds,
                reserved: $reserved,
                word_cache: $word_cache,
            }),
            LentFileLoan::Absent => ProviderLoan::Absent,
        };
        let file_inputs = FileInputs::from(($ctx, &refusal_cell));
        let resources = FileResources::from($ctx);
        let frame_res: Result<_, OperatorFault> = 'frame: {
            let plan = BoundPlanView::from(file_inputs.bound).0;
            let session = W::Eval::from((&$owner.catalog_words, provider));
            let mut inputs = session.plan(&file_inputs, $fact_cache);
            let mut eval_resources = session.resources(resources, $dictionary);
            let mut incomplete = $owner.build_incomplete_reads(
                plan,
                $node,
                $ctx.catalog,
                $ctx.file,
                $ctx.syntax_rejected,
                $partials,
            );
            if incomplete.is_empty() {
                let run_res = {
                    let mut restriction = Policy::Restriction::<'_, S, _, _, _, _>::from((
                        &$owner.classifier,
                        $buffers,
                        &$owner.operators,
                        &mut inputs,
                        &mut eval_resources,
                    ));
                    restriction.session().run(plan, $node)
                };
                if let Err(fault) = run_res {
                    break 'frame Err(fault);
                }
                let demanded = inputs.take_demanded_catalog();
                if $owner.collect_demanded_partials(inputs.fact_cache(), &demanded, $partials)
                    == Presence::Present
                {
                    incomplete = $owner.build_incomplete_reads(
                        plan,
                        $node,
                        $ctx.catalog,
                        $ctx.file,
                        $ctx.syntax_rejected,
                        $partials,
                    );
                }
                if incomplete.is_empty() {
                    let $frame = $buffers;
                    let $words_dict = eval_resources.words();
                    break 'frame Ok($on_finish);
                }
                $buffers.clear_file_memo();
            }
            loop {
                let mut active = $buffers.restricted_frame();
                let res = {
                    let mut frame = Policy::Restriction::<'_, S, _, _, _, _>::from((
                        &$owner.classifier,
                        &mut active,
                        &$owner.operators,
                        &mut inputs,
                        &mut eval_resources,
                    ));
                    RestrictionServicePort::restrict_uncertain(&mut frame, plan, $node, &incomplete)
                        .and_then(|()| frame.session().run(plan, $node))
                };
                if let Err(fault) = res {
                    active.request_ended();
                    break 'frame Err(fault);
                }
                let demanded = inputs.take_demanded_catalog();
                if $owner.collect_demanded_partials(inputs.fact_cache(), &demanded, $partials)
                    == Presence::Absent
                {
                    let out = {
                        let $frame = &mut active;
                        let $words_dict = eval_resources.words();
                        $on_finish
                    };
                    active.request_ended();
                    break 'frame Ok(out);
                }
                active.request_ended();
                incomplete = $owner.build_incomplete_reads(
                    plan,
                    $node,
                    $ctx.catalog,
                    $ctx.file,
                    $ctx.syntax_rejected,
                    $partials,
                );
            }
        };
        frame_res.map_err(|fault| map_eval_fault(fault, refusal_cell))
    }};
}

/// Constructed service owning per-node evaluation, restricted frames, and local emit publication.
pub(super) struct RuleEvalService<Answers, Policy, Op, W, I> {
    /// Answer publication policy.
    answers: Answers,
    /// Absence sensitivity and restriction policy.
    classifier: Policy,
    /// Operator name lookup policy.
    operators: Op,
    /// Word, catalog fill, and tree lookup policy.
    catalog_words: W,
    /// Worker instrumentation recorder.
    instruments: I,
}

impl<Answers, Policy, Op, W, I> Debug for RuleEvalService<Answers, Policy, Op, W, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleEvalService))
            .finish_non_exhaustive()
    }
}

/// Scoped node evaluator borrowing worker buffers and provider loan for one node execution.
pub(super) struct NodeWorkerWriter<'a, 'f, Owner, S, F, Loc, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Owning node evaluation service.
    owner: &'a Owner,
    /// Active rule's immutable file inputs.
    ctx: &'a NodeEvalContext<'a, S, S::Table>,
    /// Worker group buffers, caches, and word maps.
    worker_group: &'a mut GroupWorkerState<S, Exec>,
    /// Provider loan for lazy fills and syntax rendering.
    lent: &'a mut LentFileLoan<'f, F>,
    /// Worker span locator callback.
    locate: &'a mut Loc,
}

impl<Answers, Policy, Op, W, I> RuleEvalService<Answers, Policy, Op, W, I>
where
    Policy: CompletenessServicePort,
    Answers: AnswersServicePort,
    Op: OperatorCatalog,
    W: FileInputsServicePort,
    I: Instruments,
{
    /// Constructs a [`RuleEvalService`] with the selected completeness policy, inputs, and instruments.
    #[must_use = "Store RuleEvalService inside RuleDispatchService."]
    pub(super) fn new(
        answers: Answers,
        classifier: Policy,
        operators: Op,
        catalog_words: W,
        instruments: I,
    ) -> Self {
        Self {
            answers,
            classifier,
            operators,
            catalog_words,
            instruments,
        }
    }

    /// Unit-test wrapper delegating to `incomplete::build_incomplete_reads`.
    #[cfg(test)]
    pub(super) fn build_incomplete_reads_for_test(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        catalog: &CatalogSnapshot,
        file: FileId,
        syntax_rejected: Presence,
        partials: &[PartialRead],
    ) -> Vec<IncompleteRead> {
        self.build_incomplete_reads(plan, root, catalog, file, syntax_rejected, partials)
    }

    /// Reports a missing or empty emit table on the active location span.
    fn emit_table<T>(&self, table: NodeTable<T>) -> Option<T> {
        match table {
            NodeTable::Materialized(value) => Some(value),
            NodeTable::Absent | NodeTable::Empty => {
                self.instruments
                    .outcome(ScanPoint::RuleLocate.into(), ScanOutcome::NoTable.into());
                None
            }
        }
    }
}

impl<Answers, Policy, Op, S, I, W> RuleEvalServicePort<S, I>
    for RuleEvalService<Answers, Policy, Op, W, I>
where
    S: Tables,
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    W: FileInputsServicePort,
    I: Instruments,
{
    type Classifier = Policy;
    type Publisher = Answers;
    type TreeLookup = W::Lookup;

    fn publisher(&self) -> &Answers {
        &self.answers
    }

    fn tree_lookup(&self) -> &Self::TreeLookup {
        self.catalog_words.lookup()
    }

    fn classifier(&self) -> &Policy {
        &self.classifier
    }

    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup {
        self.catalog_words
            .relations()
            .dictionaries()
            .find(words, key)
    }

    fn child_rows<'a>(
        &self,
        tree: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.catalog_words.lookup().child_rows(tree, parent)
    }

    type Worker<'a, 'f, F, Loc, Exec>
        = NodeWorkerWriter<'a, 'f, Self, S, F, Loc, Exec>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<S> + 'a,
        'f: 'a;
}

impl<'a, 'f, Owner, S, F, Loc, Exec> NodeWorkerWriter<'a, 'f, Owner, S, F, Loc, Exec>
where
    S: Tables,
    F: FactAccess,
    Exec: RunServicePort<S>,
{
    /// Constructs a scoped node evaluator borrowing worker buffers and provider loan.
    pub(super) fn with(
        owner: &'a Owner,
        ctx: &'a NodeEvalContext<'a, S, S::Table>,
        worker_group: &'a mut GroupWorkerState<S, Exec>,
        lent: &'a mut LentFileLoan<'f, F>,
        locate: &'a mut Loc,
    ) -> Self {
        Self {
            owner,
            ctx,
            worker_group,
            lent,
            locate,
        }
    }
}

impl<'a, 'f, Owner, S, F, Loc, Exec>
    From<(
        &'a Owner,
        &'a NodeEvalContext<'a, S, S::Table>,
        &'a mut GroupWorkerState<S, Exec>,
        &'a mut LentFileLoan<'f, F>,
        &'a mut Loc,
    )> for NodeWorkerWriter<'a, 'f, Owner, S, F, Loc, Exec>
where
    S: Tables,
    F: FactAccess,
    Exec: RunServicePort<S>,
{
    fn from(
        (owner, ctx, worker_group, lent, locate): (
            &'a Owner,
            &'a NodeEvalContext<'a, S, S::Table>,
            &'a mut GroupWorkerState<S, Exec>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut Loc,
        ),
    ) -> Self {
        Self::with(owner, ctx, worker_group, lent, locate)
    }
}

impl<Answers, Policy, Op, S, F, Loc, I, W, Exec> NodeEvalServicePort<S>
    for NodeWorkerWriter<'_, '_, RuleEvalService<Answers, Policy, Op, W, I>, S, F, Loc, Exec>
where
    S: Tables,
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    W: FileInputsServicePort,
    Exec: RunServicePort<S>,
{
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<CutStep<S::Table>, FileRefusal> {
        if partials.is_empty() && self.ctx.syntax_rejected == Presence::Absent {
            match self.worker_group.buffers.table(node) {
                NodeTable::Empty => return Ok(CutStep::Empty),
                NodeTable::Materialized(table) => {
                    let rows = (*self.worker_group.buffers).as_ref().read(&table).rows();
                    return Ok(CutStep::Materialized(MaterializedCut { table, rows }));
                }
                NodeTable::Absent => {}
            }
        }
        let Self {
            owner,
            ctx,
            worker_group,
            lent,
            ..
        } = self;
        eval_node_frame!(
            owner,
            ctx,
            &mut *worker_group.buffers,
            &mut worker_group.fact_cache,
            &mut worker_group.dictionary,
            &worker_group.reserved,
            &mut worker_group.file_word_cache,
            lent,
            node,
            partials,
            |frame, _dict| match frame.table(node) {
                NodeTable::Materialized(table) => {
                    let rows = frame.as_ref().read(&table).rows();
                    CutStep::Materialized(MaterializedCut { table, rows })
                }
                NodeTable::Absent | NodeTable::Empty => CutStep::Empty,
            }
        )
    }

    fn evaluate_local_emit(
        self,
        target: LocalEmitTarget<'_>,
        mut partials: Vec<PartialRead>,
    ) -> Result<RuleAnswer<S::Answers>, FileRefusal> {
        let emit_desc = target.emit_desc;
        let node = emit_desc.node;
        let rows = target.rows;
        let Self {
            owner,
            ctx,
            worker_group,
            lent,
            locate,
        } = self;
        let buffers = &mut *worker_group.buffers;
        let fact_cache = &mut worker_group.fact_cache;
        let dictionary = &mut worker_group.dictionary;
        let reserved = &worker_group.reserved;
        let word_cache = &mut worker_group.file_word_cache;
        let answer_words = &mut worker_group.answer_words;
        eval_node_frame!(
            owner,
            ctx,
            buffers,
            fact_cache,
            dictionary,
            reserved,
            word_cache,
            lent,
            node,
            &mut partials,
            |frame, dict| {
                let loc_start = owner.instruments.enter(ScanPoint::RuleLocate.into());
                let plan = BoundPlanView::from(&ctx.group.bound).0;
                let shape = PreparedNode::from((plan, node)).shape;
                let published = match owner.emit_table(frame.table(node)) {
                    None => Ok(None),
                    Some(table) => {
                        let places = {
                            let reader = frame.as_ref().read(&table);
                            let row_count = usize::from(reader.rows());
                            let loc_cols = location_columns(shape);
                            let elem_count =
                                Count::from(usize::from(FileSummary::from(ctx.tree).elements));
                            let mut places = Vec::with_capacity(row_count);
                            for row_idx in 0_usize..row_count {
                                let row =
                                    RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                                let found = loc_cols
                                    .iter()
                                    .find_map(|spec| {
                                        let span = cell_byte_span(
                                            spec.kind,
                                            reader.column(spec.column).at(row),
                                            ctx.tree,
                                            elem_count,
                                        )?;
                                        let place = locate(span, ctx.source_bytes);
                                        (u32::from(place.line) != 0_u32
                                            || u32::from(place.column) != 0_u32)
                                            .then_some(place)
                                    })
                                    .unwrap_or(AnswerPlace {
                                        line: Line::from(0_u32),
                                        column: LineColumn::from(0_u32),
                                    });
                                places.push(found);
                            }
                            places
                        };
                        Answers::Session::<'_, S, _, _>::from((&owner.answers, frame, dict))
                            .publish(PublishAnswers {
                                words: answer_words,
                                places: AnswerPlaces::Indexed(&places),
                                plan,
                                emit: AnswerEmit {
                                    bound: emit_desc,
                                    rows,
                                    admitted: AdmittedFiles::Every,
                                    origin: NodeOrigin::File(ctx.file),
                                },
                                absent: ctx.group.absent,
                                paths: ctx.paths,
                            })
                            .map(Some)
                    }
                };
                owner.instruments.leave(loc_start, &[]);
                match published {
                    Ok(Some(ans)) if usize::from(ans.rows()) > 0_usize => RuleAnswer::Rows {
                        rows: ans,
                        words: AnswerWords::from(&*answer_words),
                        partial: partials.clone(),
                    },
                    Ok(_) => RuleAnswer::Empty {
                        partial: partials.clone(),
                    },
                    Err(refusal) => RuleAnswer::Refused(refusal),
                }
            }
        )
    }
}

impl<F> Debug for LentFile<'_, F> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LentFile))
            .field(stringify!(fields), &self.fields)
            .field(stringify!(completeness), &self.completeness)
            .finish_non_exhaustive()
    }
}

impl<F> Debug for LentFileLoan<'_, F> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Lent(file) => f.debug_tuple(stringify!(Lent)).field(file).finish(),
            Self::Absent => f.write_str(stringify!(Absent)),
        }
    }
}

impl<S, Table> Debug for NodeEvalContext<'_, S, Table> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(NodeEvalContext))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .field(stringify!(syntax_rejected), &self.syntax_rejected)
            .field(stringify!(file_language), &self.file_language)
            .finish_non_exhaustive()
    }
}
