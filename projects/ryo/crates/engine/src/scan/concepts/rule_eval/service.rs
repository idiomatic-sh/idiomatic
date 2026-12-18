// ignore: idiomatic.arch/file-length - Cohesive per-node operator evaluator combining RuleEvalService, NodeEvalServicePort session execution, restricted-frame handling, incomplete-read propagation, and certified/local emit publication.
//! Constructed [`RuleEvalService`] owning operator evaluation, restricted-frame execution,
//! incomplete-read propagation, column-based row location, and file-local emit publication.
use super::interface::{NodeEvalServicePort, RuleEvalServicePort};
use super::types::{
    CompletionTarget, CutStep, FinishState, LentFile, LentFileLoan, LocalEmitTarget,
    MaterializedCut, NodeEvalContext, NodeWorkerState, RuleFrameState,
};
use crate::answers::interface::{AnswersServicePort, AnswersSessionServicePort as _};
use crate::answers::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerPlaces, AnswerWords, NodeOrigin,
    PublishAnswers, RowKeeping,
};
use crate::completeness::interface::{
    CompletenessServicePort, RestrictionServicePort as _, SessionServicePort as _,
};
use crate::completeness::types::{IncompleteRead, IncompleteScope};
use crate::file_visit::types::GroupWorkerState;
use crate::scan::concepts::catalog_snapshot::types::{CapturedName, CatalogView};
use crate::scan::concepts::file_inputs::interface::{
    FileEvalSessionServicePort as _, FileInputsServicePort, FilePlanServicePort as _,
};
use crate::scan::concepts::file_inputs::types::{
    FileEvalParts, FileFactCache, FileInputs, FileResources, LentProvider, ProviderLoan,
    RefusalSlot,
};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    FileBytes, PartialRead, PartialTarget, RuleAnswer, ScanOutcome, ScanPoint,
};
use crate::screen::types::{Completeness, ParseRecovery, PositionWords, ProjectionCoverage};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::file_resources::interface::FileResourcesServicePort as _;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::{OperatorCall, OperatorName};
use ryo_operators::prepare::types::{BoundSource, PreparedNode, PreparedProgram};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{NodeTable, TraversalFieldWords as FieldWords};
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_programs::bind::types::{BoundEmit, BoundPlanView};
use ryo_relations::catalog::types::{Relation, RowScope, TreeReading};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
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

/// Collects catalog relations and relation names from a slice of partial reads.
struct PartialSets {
    /// Catalog relations marked partial.
    catalog: FxHashSet<Relation>,
    /// Named relations marked partial.
    named: FxHashSet<RelationName>,
}

/// Indexes `partials` into sets of catalog relations and relation names.
fn build_partial_sets(partials: &[PartialRead]) -> PartialSets {
    let mut catalog: FxHashSet<Relation> = FxHashSet::default();
    let mut named: FxHashSet<RelationName> = FxHashSet::default();
    for partial in partials {
        match PartialTarget::from(&partial.relation) {
            PartialTarget::Catalog(rel) => {
                let _inserted = catalog.insert(rel);
            }
            PartialTarget::Named(name) => {
                let _inserted = named.insert(name.clone());
            }
        }
    }
    PartialSets { catalog, named }
}

/// Retained sub-services and recorder shared across all node executions.
pub(super) struct RuleEvalPolicies<Answers, Policy, Op, W, I> {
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

/// Constructed node evaluation service or active single-node execution session.
pub(super) struct RuleEvalService<P, State = ()> {
    /// Retained sub-services and recorder.
    policies: P,
    /// Idle `()` on root service, or active worker/frame state on a session.
    state: State,
}

impl<P, State> Debug for RuleEvalService<P, State> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleEvalService))
            .finish_non_exhaustive()
    }
}

impl<P> AsRef<P> for RuleEvalService<P> {
    fn as_ref(&self) -> &P {
        &self.policies
    }
}

impl<Answers, Policy, Op, W, I> RuleEvalService<RuleEvalPolicies<Answers, Policy, Op, W, I>>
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
            policies: RuleEvalPolicies {
                answers,
                classifier,
                operators,
                catalog_words,
                instruments,
            },
            state: (),
        }
    }

    #[cfg(test)]
    pub(super) fn check_incomplete_reads(
        &self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        catalog: &CatalogSnapshot,
        file: FileId,
        syntax_rejected: Presence,
        partials: &[PartialRead],
    ) -> Vec<IncompleteRead> {
        RuleEvalService {
            policies: &self.policies,
            state: (),
        }
        .build_incomplete_reads(plan, root, catalog, file, syntax_rejected, partials)
    }

    #[cfg(test)]
    pub(super) fn check_emit_table<T>(&self, table: NodeTable<T>) -> Option<T> {
        RuleEvalService {
            policies: &self.policies,
            state: (),
        }
        .emit_table(table)
    }
}

/// Shared catalog, file, syntax, and partial-set inputs for [`IncompleteRead`] scanning.
struct IncompleteContext<'a> {
    /// Static catalog snapshot.
    catalog: &'a CatalogSnapshot,
    /// Currently evaluated file id.
    file: FileId,
    /// Whether syntax recovery left the file incomplete.
    syntax_rejected: Presence,
    /// Indexed catalog and named partial relations.
    sets: &'a PartialSets,
}

impl<Answers, Policy, Op, W, I, State>
    RuleEvalService<&'_ RuleEvalPolicies<Answers, Policy, Op, W, I>, State>
where
    Policy: CompletenessServicePort,
    Answers: AnswersServicePort,
    Op: OperatorCatalog,
    W: FileInputsServicePort,
    I: Instruments,
{
    /// Builds [`IncompleteRead`] entries for every partial or syntax-incomplete input reaching `root`.
    fn build_incomplete_reads(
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
        let sets = build_partial_sets(partials);
        let ctx = IncompleteContext {
            catalog,
            file,
            syntax_rejected,
            sets: &sets,
        };
        let mut visited: FxHashSet<PlanNodeId> = FxHashSet::default();
        let mut stack = vec![root];
        let mut seen_out: FxHashSet<IncompleteRead> = FxHashSet::default();
        let mut out = Vec::new();
        while let Some(node_id) = stack.pop() {
            if !visited.insert(node_id) {
                continue;
            }
            let prepared = PreparedNode::from((plan, node_id));
            for &src in prepared.inputs {
                stack.push(src);
            }
            for source in prepared.sources {
                self.collect_source_incomplete(
                    source,
                    prepared.call,
                    node_id,
                    &ctx,
                    &mut seen_out,
                    &mut out,
                );
            }
        }
        out
    }

    /// Evaluates one bound input source of `node_id` and records any resulting [`IncompleteRead`].
    fn collect_source_incomplete(
        &self,
        source: &BoundSource,
        call: &OperatorCall,
        node_id: PlanNodeId,
        ctx: &IncompleteContext<'_>,
        seen_out: &mut FxHashSet<IncompleteRead>,
        out: &mut Vec<IncompleteRead>,
    ) {
        match source {
            BoundSource::Tree { relation, .. } => {
                if ctx.syntax_rejected == Presence::Present {
                    push_incomplete(seen_out, out, node_id, IncompleteScope::File(ctx.file));
                }
                let rel_name = CapturedName::from((ctx.catalog, *relation)).0;
                if ctx.sets.catalog.contains(relation)
                    || rel_name
                        .as_ref()
                        .is_some_and(|name| ctx.sets.named.contains(name))
                {
                    push_incomplete(
                        seen_out,
                        out,
                        node_id,
                        catalog_scope(ctx.catalog, *relation, ctx.file),
                    );
                }
            }
            BoundSource::Catalog { relation, .. } => {
                let rel_name = CapturedName::from((ctx.catalog, *relation)).0;
                if ctx.sets.catalog.contains(relation)
                    || rel_name
                        .as_ref()
                        .is_some_and(|name| ctx.sets.named.contains(name))
                {
                    push_incomplete(
                        seen_out,
                        out,
                        node_id,
                        catalog_scope(ctx.catalog, *relation, ctx.file),
                    );
                }
                if ctx.syntax_rejected == Presence::Present
                    && CatalogView::from((ctx.catalog, *relation)).tree_reading
                        != TreeReading::Filled
                {
                    push_incomplete(seen_out, out, node_id, IncompleteScope::File(ctx.file));
                }
            }
            BoundSource::Other => {
                if !ctx.sets.named.is_empty()
                    && self.policies.operators.name(call) == OperatorName::Base
                {
                    push_incomplete(seen_out, out, node_id, IncompleteScope::File(ctx.file));
                }
            }
            BoundSource::Node(_) => {}
        }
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
            if self
                .policies
                .catalog_words
                .extend_partials_for(cache, rel, partials)
                == Presence::Present
            {
                added = Presence::Present;
            }
        }
        added
    }

    /// Report a missing or empty emit table on the active location span.
    fn emit_table<T>(&self, table: NodeTable<T>) -> Option<T> {
        match table {
            NodeTable::Materialized(value) => Some(value),
            NodeTable::Absent | NodeTable::Empty => {
                self.policies
                    .instruments
                    .outcome(ScanPoint::RuleLocate.into(), ScanOutcome::NoTable.into());
                None
            }
        }
    }
}

impl<Answers, Policy, Op, S, I, W> RuleEvalServicePort<S, I>
    for RuleEvalService<RuleEvalPolicies<Answers, Policy, Op, W, I>>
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

    fn publisher(&self) -> &Answers {
        &self.policies.answers
    }

    fn classifier(&self) -> &Policy {
        &self.policies.classifier
    }

    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup {
        self.policies
            .catalog_words
            .relations()
            .dictionaries()
            .find(words, key)
    }

    fn child_rows<'a>(
        &self,
        tree: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.policies
            .catalog_words
            .lookup()
            .child_rows(tree, parent)
    }

    type Worker<'a, 'f, F, Loc, Exec>
        = RuleEvalService<
        &'a RuleEvalPolicies<Answers, Policy, Op, W, I>,
        NodeWorkerState<'a, 'f, S, F, Loc, Exec>,
    >
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<S> + 'a,
        'f: 'a;
}

impl<'a, 'f, R, P, S, F, Loc, Exec>
    From<(
        &'a R,
        &'a NodeEvalContext<'a, S, S::Table>,
        &'a mut GroupWorkerState<S, Exec>,
        &'a mut LentFileLoan<'f, F>,
        &'a mut Loc,
    )> for RuleEvalService<&'a P, NodeWorkerState<'a, 'f, S, F, Loc, Exec>>
where
    R: AsRef<P>,
    S: Tables,
    F: FactAccess,
    Exec: RunServicePort<S>,
{
    fn from(
        (owner, ctx, worker_group, lent, locate): (
            &'a R,
            &'a NodeEvalContext<'a, S, S::Table>,
            &'a mut GroupWorkerState<S, Exec>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut Loc,
        ),
    ) -> Self {
        Self {
            policies: owner.as_ref(),
            state: NodeWorkerState {
                ctx,
                worker_group,
                lent,
                locate,
            },
        }
    }
}

impl<Answers, Policy, Op, S, F, Loc, I, W, Exec> NodeEvalServicePort<S>
    for RuleEvalService<
        &'_ RuleEvalPolicies<Answers, Policy, Op, W, I>,
        NodeWorkerState<'_, '_, S, F, Loc, Exec>,
    >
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
        if partials.is_empty() && self.state.ctx.syntax_rejected == Presence::Absent {
            match self.state.worker_group.buffers.table(node) {
                NodeTable::Empty => return Ok(CutStep::Empty),
                NodeTable::Materialized(table) => {
                    let rows = self.state.worker_group.buffers.as_ref().read(&table).rows();
                    return Ok(CutStep::Materialized(MaterializedCut { table, rows }));
                }
                NodeTable::Absent => {}
            }
        }
        match self.run_frame(node, partials, CompletionTarget::Cut(node))? {
            FrameResult::Cut(step) => Ok(step),
            FrameResult::Local(_) => Ok(CutStep::Empty),
        }
    }

    fn evaluate_local_emit(
        self,
        target: LocalEmitTarget<'_>,
        mut partials: Vec<PartialRead>,
    ) -> Result<RuleAnswer<S::Answers>, FileRefusal> {
        let node = target.emit_desc.node;
        let completion = CompletionTarget::Local {
            emit_desc: target.emit_desc,
            rows: target.rows,
        };
        match self.run_frame(node, &mut partials, completion)? {
            FrameResult::Local(answer) => Ok(answer),
            FrameResult::Cut(_) => Ok(RuleAnswer::Empty { partial: partials }),
        }
    }
}

/// Output produced by finishing an operator frame for either a cut step or a local emit.
enum FrameResult<S>
where
    S: Tables,
{
    /// Materialized cut table or empty verdict.
    Cut(CutStep<S::Table>),
    /// Published file-local answer.
    Local(RuleAnswer<S::Answers>),
}

impl<'a, Answers, Policy, Op, S, F, Loc, I, W, Exec>
    RuleEvalService<
        &'a RuleEvalPolicies<Answers, Policy, Op, W, I>,
        NodeWorkerState<'a, '_, S, F, Loc, Exec>,
    >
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
    /// Prepares file inputs/resources and executes `node` inside normal and restricted frames.
    fn run_frame(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
        target: CompletionTarget<'a>,
    ) -> Result<FrameResult<S>, FileRefusal> {
        let Self { policies, state } = self;
        let NodeWorkerState {
            ctx,
            worker_group,
            lent,
            locate,
        } = state;
        let absent_id = match ctx.group.absent {
            AbsentWord::Known(id) => id,
            AbsentWord::Missing => TextId::from(0_u32),
        };
        let refusal_cell = OnceCell::new();
        let provider = match lent {
            LentFileLoan::Lent(file) => ProviderLoan::Lent(LentProvider {
                facts: &mut *file.facts,
                file_words: &mut *file.fact_words,
                language: ctx.language_name,
                bounds: ctx.bounds,
                reserved: &worker_group.reserved,
                word_cache: &mut worker_group.file_word_cache,
            }),
            LentFileLoan::Absent => ProviderLoan::Absent,
        };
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
            position_words: PositionWords::NotProjected,
            kind_words: ctx.group.kind_words.as_ref(),
            field_words: FieldWords::Fixed(ctx.group.fixed_field_words.as_ref()),
            text_kinds: &ctx.group.text_kinds,
            bound: &ctx.group.bound,
            catalog: ctx.catalog,
            cache: &worker_group.fact_cache,
            hosted: ctx.hosted,
            binding_hosted: ctx.binding_hosted,
            named_tables: ctx.named_tables,
            named_errors: ctx.named_errors,
            project_tables: ctx.project_tables,
            refusal_out: RefusalSlot::Capture(&refusal_cell),
            walk: ctx.walk,
            file_language: ctx.file_language,
        };
        let resources = FileResources {
            symbols: &mut worker_group.dictionary,
            paths: ctx.paths,
            absent: absent_id,
            source: ctx.source_bytes,
        };
        let frame_service = RuleEvalService {
            policies,
            state: RuleFrameState {
                ctx,
                buffers: &mut worker_group.buffers,
                answer_words: &mut worker_group.answer_words,
                fact_cache: &worker_group.fact_cache,
                inputs,
                resources,
                provider,
                locate,
                target,
            },
        };
        frame_service
            .execute_frame(node, partials)
            .map_err(|fault| match refusal_cell.into_inner() {
                Some(typed) if matches!(fault, OperatorFault::Fill(_)) => typed,
                _ => FileRefusal::Operator(fault),
            })
    }
}

impl<'a, Answers, Policy, Op, S, F, Loc, I, W, Exec>
    RuleEvalService<
        &'a RuleEvalPolicies<Answers, Policy, Op, W, I>,
        RuleFrameState<'a, '_, S, F, Loc, Exec>,
    >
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
    /// Retries across restricted frames until newly demanded lazy coverage stabilizes.
    fn execute_frame(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<FrameResult<S>, OperatorFault> {
        let Self { policies, state } = self;
        let stateless = RuleEvalService {
            policies,
            state: (),
        };
        let plan = BoundPlanView::from(state.inputs.bound).0;
        let catalog = state.inputs.catalog;
        let file = state.inputs.file;
        let syntax_rejected = state.ctx.syntax_rejected;
        let mut session = W::Eval::from((
            &policies.catalog_words,
            state.inputs,
            state.resources,
            state.provider,
        ));
        let FileEvalParts {
            plan: mut inputs,
            mut resources,
        } = session.split();
        let build_incomplete = |parts: &[PartialRead]| {
            stateless.build_incomplete_reads(plan, node, catalog, file, syntax_rejected, parts)
        };
        let mut incomplete = build_incomplete(partials);
        if incomplete.is_empty() {
            {
                let mut restriction = Policy::Restriction::<'_, S, _, _, _, _>::from((
                    &policies.classifier,
                    state.buffers,
                    &policies.operators,
                    &mut inputs,
                    &mut resources,
                ));
                restriction.session().run(plan, node)?;
            }
            let demanded = inputs.take_demanded_catalog();
            if stateless.collect_demanded_partials(state.fact_cache, &demanded, partials)
                == Presence::Present
            {
                incomplete = build_incomplete(partials);
            }
            if incomplete.is_empty() {
                return Ok(RuleEvalService {
                    policies,
                    state: FinishState {
                        ctx: state.ctx,
                        frame: state.buffers,
                        dictionary: resources.words(),
                        answer_words: state.answer_words,
                        locate: state.locate,
                        target: state.target,
                    },
                }
                .finish_in_frame(partials));
            }
            state.buffers.clear_file_memo();
        }
        loop {
            let mut active = state.buffers.restricted_frame();
            let result = {
                let mut frame = Policy::Restriction::<'_, S, _, _, _, _>::from((
                    &policies.classifier,
                    &mut active,
                    &policies.operators,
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
            if stateless.collect_demanded_partials(state.fact_cache, &demanded, partials)
                == Presence::Absent
            {
                let output = RuleEvalService {
                    policies,
                    state: FinishState {
                        ctx: state.ctx,
                        frame: &mut active,
                        dictionary: resources.words(),
                        answer_words: state.answer_words,
                        locate: state.locate,
                        target: state.target,
                    },
                }
                .finish_in_frame(partials);
                active.request_ended();
                return Ok(output);
            }
            active.request_ended();
            incomplete = build_incomplete(partials);
        }
    }
}

impl<Answers, Policy, Op, S, Run, Loc, I, W>
    RuleEvalService<&'_ RuleEvalPolicies<Answers, Policy, Op, W, I>, FinishState<'_, S, Run, Loc>>
where
    S: Tables,
    Answers: AnswersServicePort,
    Policy: CompletenessServicePort,
    Op: OperatorCatalog,
    Run: RunServicePort<S>,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    W: FileInputsServicePort,
{
    /// Consumes the stable frame result according to `target` without re-passing dependencies.
    fn finish_in_frame(self, partials: &[PartialRead]) -> FrameResult<S> {
        match self.state.target {
            CompletionTarget::Cut(cut_node) => match self.state.frame.table(cut_node) {
                NodeTable::Materialized(table) => {
                    let rows = self.state.frame.as_ref().read(&table).rows();
                    FrameResult::Cut(CutStep::Materialized(MaterializedCut { table, rows }))
                }
                NodeTable::Absent | NodeTable::Empty => FrameResult::Cut(CutStep::Empty),
            },
            CompletionTarget::Local { emit_desc, rows } => {
                FrameResult::Local(self.publish_local_emit(emit_desc, rows, partials))
            }
        }
    }

    /// Locates and publishes one finished local emit table without deep nesting.
    fn publish_local_emit(
        self,
        emit_desc: &BoundEmit,
        rows: RowKeeping,
        partials: &[PartialRead],
    ) -> RuleAnswer<S::Answers> {
        let Self { policies, state } = self;
        let loc_start = policies.instruments.enter(ScanPoint::RuleLocate.into());
        let plan = BoundPlanView::from(&state.ctx.group.bound).0;
        let shape = PreparedNode::from((plan, emit_desc.node)).shape;
        let table_handle = state.frame.table(emit_desc.node);
        let published = match (RuleEvalService {
            policies,
            state: (),
        })
        .emit_table(table_handle)
        {
            None => Ok(None),
            Some(table) => {
                let places = {
                    let reader = state.frame.as_ref().read(&table);
                    let row_count = usize::from(reader.rows());
                    let loc_cols = location_columns(shape);
                    let elem_count =
                        Count::from(usize::from(FileSummary::from(state.ctx.tree).elements));
                    let mut places = Vec::with_capacity(row_count);
                    for row_idx in 0_usize..row_count {
                        let row = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                        let found = loc_cols
                            .iter()
                            .find_map(|spec| {
                                let span = cell_byte_span(
                                    spec.kind,
                                    reader.column(spec.column).at(row),
                                    state.ctx.tree,
                                    elem_count,
                                )?;
                                let place = (state.locate)(span, state.ctx.source_bytes);
                                (u32::from(place.line) != 0_u32 || u32::from(place.column) != 0_u32)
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
                Answers::Session::<'_, S, _, _>::from((
                    &policies.answers,
                    state.frame,
                    state.dictionary,
                ))
                .publish(PublishAnswers {
                    words: state.answer_words,
                    places: AnswerPlaces::Indexed(&places),
                    plan,
                    emit: AnswerEmit {
                        bound: emit_desc,
                        rows,
                        admitted: AdmittedFiles::Every,
                        origin: NodeOrigin::File(state.ctx.file),
                    },
                    absent: state.ctx.group.absent,
                    paths: state.ctx.paths,
                })
                .map(Some)
            }
        };
        policies.instruments.leave(loc_start, &[]);
        match published {
            Ok(Some(ans)) if usize::from(ans.rows()) > 0_usize => RuleAnswer::Rows {
                rows: ans,
                words: AnswerWords::from(&*state.answer_words),
                partial: partials.to_vec(),
            },
            Ok(_) => RuleAnswer::Empty {
                partial: partials.to_vec(),
            },
            Err(refusal) => RuleAnswer::Refused(refusal),
        }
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
