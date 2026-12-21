// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive per-file evaluation service combining EvaluationService, project layout population, named relation reads, carry/frontier flushing, and scoped lazy-fill refusal propagation.

//! Constructed [`EvaluationService`] driving per-file screening, project layout population,
//! rule dispatch, carry/frontier flushing, and scoped lazy-fill refusal propagation.
use super::interface::{EvaluationServicePort, EvaluationSessionServicePort};
use super::types::{BindingOrder, EvalFileView, EvalLoopContext, LoadSharing};
use crate::answers::types::{AbsentWord, AnswerPlace};
use crate::file_visit::types::{FileDemand, FrozenScan, GroupKey, ReleaseTurn, ScanScratch};
use crate::project_tables::interface::{FileTablesServicePort as _, ProjectTablesServicePort};
use crate::project_tables::types::FileTablesRequest;
use crate::scan::concepts::catalog_snapshot::types::{
    CapturedExtent, CapturedName, CapturedShape, CatalogView,
};
use crate::scan::concepts::crossing_origins::interface::{
    CrossingOriginsServicePort, CrossingTablesServicePort as _,
};
use crate::scan::concepts::crossing_origins::types::{BatchPopulation, CarryBatch};
use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::{
    FailedRelations, FileFactCache, LazyFillState, RelationSlot,
};
use crate::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, GroupCopyServicePort as _, NamedReadServicePort as _,
};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, GroupTableCopy, NamedEntry, NamedReadBuffers, NamedReadContext,
    NamedReadResult,
};
use crate::scan::concepts::outcomes::types::QueuedFrontiers;
use crate::scan::concepts::outcomes::types::{FrontierScope, QueuedFrontier, QueuedFrontierKind};
use crate::scan::concepts::rule_dispatch::interface::{
    RuleDispatchServicePort, RuleTurnServicePort,
};
use crate::scan::concepts::rule_dispatch::types::{
    GroupLayoutKey, PopulatedLayouts, RuleDispatchState, RuleLoopContext,
};
use crate::scan::concepts::rule_eval::types::LentFileLoan;
use crate::scan::concepts::screening_pass::interface::{
    ScreenedFileServicePort, ScreeningPassServicePort,
};
use crate::scan::concepts::screening_pass::types::{FileLend, LentWalk, ScreenedFile};
use crate::scan::concepts::upfront_fill::interface::{
    GroupSyncServicePort, UpfrontFillServicePort,
};
use crate::scan::constants::{SOFT_CAP_FILE_FIELD_WORDS, SOFT_CAP_POSITION_WORDS};
use crate::scan::errors::{FileRefusal, ScanError};
use crate::scan::interface::{CarryWriterServicePort as _, CrossFileSinkServicePort};
use crate::scan::types::{
    BindingLayout, BindingPlace, CarriedBlock, CarrySource, CarryTable, CutFrontier, EnabledRule,
    FileAnswers, FileBytes, FileLanguage, FileRead, LanguageWalkSnapshot, ManifestRole,
    PartialRead, ProjectNotes, RuleAnswer, RuleCount, ScanCounters, ScanFile, ScanPoint,
    ScanResult,
};
use crate::screen::interface::{ScreenCleanupServicePort as _, ScreenServicePort};
use crate::screen::types::Verdict;
use core::cell::OnceCell;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::{Bytes, SyntaxCompleteness};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::types::FileRelation;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::prefix::interface::{PrefixSelectionServicePort as _, PrefixServicePort as _};
use ryo_operators::prefix_pass::interface::PrefixPassServicePort as _;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{FrameColoring, NativeExtent, PrefixPassInput};
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::{
    BoundCutView, BoundEmitView, BoundInputView, BoundNodeView, BoundPlanView, BoundPrograms,
    BoundReadsView, InputSource,
};
use ryo_relations::catalog::types::{
    Expansions, FactForm, NodeExtent, Relation, RowScope, TreeReading,
};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::TextCount;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{ByteSpan, Count, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::locate::types::{Line, LineColumn, Place, PlaceBytes};
use ryo_tree::tree_read::types::{FileSummary, Presence};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Minimum number of language groups requiring cross-group fact cache synchronization.
const SINGLE_LOAD_GROUP_LIMIT: usize = 1_usize;

/// Infallible continuation pairing updated state with an intermediate value without bare tuples.
struct EvalStep<State, Out> {
    /// Updated evaluation session continuing the phase.
    next: State,
    /// Output produced by the completed step.
    value: Out,
}

/// Fallible continuation pairing updated state with either a value or a refusal without bare tuples.
enum EvalResult<State, Out> {
    /// Step succeeded.
    Ok {
        /// Updated evaluation session continuing the phase.
        next: State,
        /// Output produced by the completed step.
        value: Out,
    },
    /// Step failed with a per-file refusal.
    Err {
        /// Updated evaluation session ready for cleanup.
        next: State,
        /// Refusal raised by the failed step.
        error: FileRefusal,
    },
}

/// Validated project tables, partial reads, and call count for one `(group, layout)` slot.
struct LayoutFill<T> {
    /// Filled project tables for this layout.
    tables: Vec<NamedEntry<T>>,
    /// Partial reads returned by `FileTablesServicePort`.
    partial: Vec<PartialRead>,
    /// Number of project reads executed.
    visit_projects: Count,
}

/// Which boundary of a canonical binding's execution is releasing expired frame slots.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReleasePhase {
    /// Before evaluating the binding, release slots expired by skipped predecessor bindings.
    BeforeBinding,
    /// After evaluating the binding, release slots whose last turn is this binding.
    AfterBinding,
}

/// Per-group dense release-turn cursor.
#[derive(Clone, Copy)]
struct GroupTurnCursor {
    /// Target group tracked by this cursor.
    group: GroupKey,
    /// Next unreleased or last observed turn for `group`.
    turn: ReleaseTurn,
}

/// Applies `FileRefusal::IncompleteFill` ONLY to non-certified, non-`SyntaxRejected`,
/// non-`Refused` rules whose group suffered a hard lazy fill failure on a relation the rule reads.
fn apply_scoped_lazy_failures<A>(
    failed_by_group: &FxHashMap<GroupKey, Vec<Relation>>,
    file_language: FileLanguage,
    rules: &[EnabledRule],
    certified_rules: &FxHashSet<Count>,
    shared: &FrozenScan<'_>,
    findings: &mut FileAnswers<A>,
    first_finding_idx: Count,
) {
    if failed_by_group.is_empty() {
        return;
    }
    for (rule_idx, (enabled, outcome)) in rules
        .iter()
        .zip(
            findings
                .rules
                .iter_mut()
                .skip(usize::from(first_finding_idx)),
        )
        .enumerate()
    {
        if certified_rules.contains(&Count::from(rule_idx))
            || matches!(
                outcome.answer,
                RuleAnswer::SyntaxRejected | RuleAnswer::Refused(_)
            )
        {
            continue;
        }
        let Some(spec) = shared.bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language: file_language,
        };
        let Some(failed_rels) = failed_by_group.get(&key) else {
            continue;
        };
        let Some(group) = shared.groups.0.get(&key) else {
            continue;
        };
        let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
            continue;
        };
        let Ok(reads) = BoundReadsView::from((&group.bound, binding_num)).0 else {
            continue;
        };
        if reads
            .filled
            .iter()
            .any(|filled| failed_rels.contains(&filled.relation))
        {
            outcome.answer = RuleAnswer::Refused(FileRefusal::IncompleteFill);
        }
    }
}

#[cfg(test)]
pub(super) fn apply_scoped_lazy_failures_for_test<A>(
    failed_by_group: &FxHashMap<GroupKey, Vec<Relation>>,
    file_language: FileLanguage,
    rules: &[EnabledRule],
    certified_rules: &FxHashSet<Count>,
    shared: &FrozenScan<'_>,
    findings: &mut FileAnswers<A>,
    first_finding_idx: Count,
) {
    apply_scoped_lazy_failures(
        failed_by_group,
        file_language,
        rules,
        certified_rules,
        shared,
        findings,
        first_finding_idx,
    );
}

/// Checks whether `rules` visits each prepared group's dense `BindingNumber`s in strictly ascending order.
fn is_canonical_binding_order(
    rules: &[EnabledRule],
    language: FileLanguage,
    shared: &FrozenScan<'_>,
) -> BindingOrder {
    let mut last_by_group: Vec<GroupTurnCursor> = Vec::new();
    for enabled in rules {
        let Some(spec) = shared.bindings.get(usize::from(enabled.binding.0)) else {
            continue;
        };
        let key = GroupKey {
            load: spec.load,
            language,
        };
        let Some(group) = shared.groups.0.get(&key) else {
            continue;
        };
        let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
            continue;
        };
        let turn = ReleaseTurn(usize::from(binding_num.0));
        if let Some(entry) = last_by_group.iter_mut().find(|cursor| cursor.group == key) {
            if turn <= entry.turn {
                return BindingOrder::NonCanonical;
            }
            entry.turn = turn;
        } else {
            last_by_group.push(GroupTurnCursor { group: key, turn });
        }
    }
    BindingOrder::Canonical
}

/// Resolves the active [`NativeExtent`] for `relation` using the same contract as `FileInputs::native_extent`.
fn resolve_prefix_native_extent<S>(
    bound: &BoundPrograms,
    walk: &LanguageWalkSnapshot,
    catalog: &CatalogSnapshot,
    cache: &FileFactCache<S>,
    relation: RelationInput,
) -> NativeExtent
where
    S: Tables,
{
    let resolve_tree_extent = |rel: Relation| match CatalogView::from((catalog, rel)).tree_reading {
        TreeReading::Nodes | TreeReading::Edges | TreeReading::Places | TreeReading::TokenLinks => {
            match CatalogView::from((catalog, rel)).fact_form {
                Some(FactForm::NodeTable(_)) => {
                    let expansions = if walk.expansions_included.contains(&rel) {
                        Expansions::Included
                    } else {
                        Expansions::Excluded
                    };
                    match CapturedExtent::from((catalog, rel, expansions)).0 {
                        NodeExtent::Own => NativeExtent::Own,
                        NodeExtent::Embedded => NativeExtent::Whole,
                    }
                }
                Some(FactForm::Filled { .. }) | None => NativeExtent::Own,
            }
        }
        TreeReading::Filled => NativeExtent::Filled,
    };
    match BoundInputView::from((bound, relation)).0 {
        InputSource::Absent => match walk.input_relations.get(&relation).copied() {
            Some(rel) => resolve_tree_extent(rel),
            None => {
                if walk.expansions_included.iter().any(|&rel| {
                    matches!(
                        CatalogView::from((catalog, rel)).fact_form,
                        Some(FactForm::NodeTable(_))
                    ) && CapturedExtent::from((catalog, rel, Expansions::Included)).0
                        == NodeExtent::Embedded
                }) {
                    NativeExtent::Whole
                } else {
                    NativeExtent::Own
                }
            }
        },
        InputSource::Named(_) | InputSource::Project(_) | InputSource::Hosted(_) => {
            NativeExtent::Filled
        }
        InputSource::Filled(rel) => {
            let ordinal = CatalogView::from((catalog, rel)).number;
            if matches!(
                cache
                    .slots
                    .get(usize::from(ordinal))
                    .and_then(OnceCell::get),
                Some(RelationSlot::Table(_))
            ) {
                return NativeExtent::Filled;
            }
            resolve_tree_extent(rel)
        }
    }
}

/// Constructed service owning per-file screening, evaluation, and rule dispatch.
pub(super) struct EvaluationService<Pass, Dispatch, U, I> {
    /// Two-pass per-file screening collaborator.
    pass: Pass,
    /// Per-rule dispatch child service.
    dispatch: Dispatch,
    /// Resolve and propagate file relations.
    upfront: U,
    /// Measuring adapter.
    instruments: I,
}

impl<Pass, Dispatch, U, I> Debug for EvaluationService<Pass, Dispatch, U, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(EvaluationService))
            .finish_non_exhaustive()
    }
}

/// Borrowed per-file evaluation writer binding an [`EvaluationService`] owner, scratch buffers,
/// cross-file sink, project policies, and optional fact loan.
pub(super) struct EvalSessionWriter<'a, 's, 'f, Owner, S, L, I, X, Exec, P, O, F>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Owning evaluation service.
    owner: &'a Owner,
    /// Borrowed per-worker scratch buffers and group caches.
    scratch: &'a mut ScanScratch<'s, S, L, (), I, Exec>,
    /// Borrowed cross-file carry and frontier sink.
    sink: &'a mut X,
    /// Project table providers for selected layouts.
    projects: &'a [P],
    /// File observation adapter for project layout reads.
    file_project: &'a O,
    /// Language file loan (`Lent`) or absence (`Absent`) for this file visit.
    lent: LentFileLoan<'f, F>,
}

/// Immutable per-file evaluation inputs computed once before executing rule turns.
struct EvalPhaseInputs<Table> {
    /// Active prepared group keys matching the visited file's language.
    group_keys: Vec<GroupKey>,
    /// Whether syntax recovery left the file incomplete.
    syntax_rejected: Presence,
    /// Producing language name for this file.
    language_name: LanguageName,
    /// Initial binding refusals keyed by enabled rule index.
    initial_refusals: FxHashMap<Count, FileRefusal>,
    /// Populated project layout tables and partials.
    populated: PopulatedLayouts<Table>,
    /// Named relation tables read for active groups.
    group_named: BTreeMap<GroupKey, NamedReadResult<Table>>,
    /// Whether multiple prepared groups share this file's language.
    load_sharing: LoadSharing,
    /// Whether enabled rules visit each prepared group's bindings in canonical order.
    canonical_order: BindingOrder,
}

/// Staged carry batches, runtime accumulators, and completion state for one file evaluation.
struct EvalPhaseRuntime<Table> {
    /// Per-file evaluation and reset counters.
    counters: ScanCounters,
    /// Index of this file's first finding entry in `findings.rules`.
    first_finding_idx: Count,
    /// Early project table refusal, if layout population failed.
    project_err: Option<FileRefusal>,
    /// Staged carry batches keyed by prepared group.
    group_batches: BTreeMap<GroupKey, CarryBatch<Table>>,
    /// Monotonic block counter across carried groups.
    next_block: CarriedBlock,
    /// Pending frontiers flushed after carry.
    queued_frontiers: QueuedFrontiers,
    /// Rule indices certified via the fast path during this file evaluation.
    certified_rules: FxHashSet<Count>,
    /// Per-group dense release cursors updated across canonical rule turns.
    next_unreleased: Vec<GroupTurnCursor>,
}

/// Named relation schema paired with its resolved worker table shape.
struct NamedRelationShape {
    /// Relation name declared on the language schema.
    relation: RelationName,
    /// Table column shape computed from catalog/language schemas.
    shape: Shape,
}

/// Split per-file evaluation bookkeeping separating immutable turn inputs from mutable accumulators.
struct EvalPhaseState<Table> {
    /// Immutable inputs read across named passes, prefix passes, and rule turns.
    inputs: EvalPhaseInputs<Table>,
    /// Mutable accumulators updated during rule dispatch, carry flushing, and group reset.
    runtime: EvalPhaseRuntime<Table>,
}

impl<Pass, Dispatch, U, I> EvaluationService<Pass, Dispatch, U, I>
where
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    U: UpfrontFillServicePort,
{
    /// Constructs an [`EvaluationService`] owning the injected pass, dispatch, upfront fill, and instruments.
    #[must_use = "Store EvaluationService inside FileLendService."]
    pub(super) fn new(pass: Pass, dispatch: Dispatch, upfront: U, instruments: I) -> Self {
        Self {
            pass,
            dispatch,
            upfront,
            instruments,
        }
    }
}

impl<'a, 's, 'f, Owner, S, L, I, X, Exec, P, O, F>
    EvalSessionWriter<'a, 's, 'f, Owner, S, L, I, X, Exec, P, O, F>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Binds owning evaluation policy, worker scratch, cross-file sink, project suppliers, and file loan.
    pub(super) fn with(
        owner: &'a Owner,
        scratch: &'a mut ScanScratch<'s, S, L, (), I, Exec>,
        sink: &'a mut X,
        projects: &'a [P],
        file_project: &'a O,
        lent: LentFileLoan<'f, F>,
    ) -> Self {
        Self {
            owner,
            scratch,
            sink,
            projects,
            file_project,
            lent,
        }
    }
}

impl<'v, S: Tables> From<(&'v EvalFileView<'v>, &'v EvalPhaseInputs<S::Table>)>
    for EvalLoopContext<'v, S>
{
    fn from((view, inputs): (&'v EvalFileView<'v>, &'v EvalPhaseInputs<S::Table>)) -> Self {
        Self(RuleLoopContext {
            file: view.file,
            source_bytes: view.source_bytes,
            syntax_rejected: inputs.syntax_rejected,
            language_name: &inputs.language_name,
            initial_refusals: &inputs.initial_refusals,
            verdicts: view.verdicts,
            populated: &inputs.populated,
            group_named: &inputs.group_named,
        })
    }
}

impl<S, I, Pass, Dispatch, U> EvaluationServicePort<S, I>
    for EvaluationService<Pass, Dispatch, U, I>
where
    S: Tables,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Dispatch: RuleDispatchServicePort<S> + Send + Sync,
    U: UpfrontFillServicePort + Send + Sync,
{
    type Pass = Pass;
    type Dispatch = Dispatch;
    type Upfront = U;

    fn pass(&self) -> &Pass {
        &self.pass
    }

    fn dispatch(&self) -> &Dispatch {
        &self.dispatch
    }

    fn upfront(&self) -> &U {
        &self.upfront
    }

    fn instruments(&self) -> &I {
        &self.instruments
    }

    type Session<'a, 's, 'f, L, X, Exec, P, O, F>
        = EvalSessionWriter<'a, 's, 'f, Self, S, L, I, X, Exec, P, O, F>
    where
        Self: 'a,
        S: 'a,
        I: 'a,
        's: 'a,
        'f: 'a,
        L: Locate + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        Exec: RunServicePort<S> + 'a,
        F: FactAccess + 'f;
}

impl<'a, 's, 'f, Owner, S, L, I, X, Exec, P, O, F>
    From<(
        &'a Owner,
        &'a mut ScanScratch<'s, S, L, (), I, Exec>,
        &'a mut X,
        &'a [P],
        &'a O,
        LentFileLoan<'f, F>,
    )> for EvalSessionWriter<'a, 's, 'f, Owner, S, L, I, X, Exec, P, O, F>
where
    S: Tables,
    Exec: RunServicePort<S>,
    F: FactAccess,
{
    fn from(
        (owner, scratch, sink, projects, file_project, lent): (
            &'a Owner,
            &'a mut ScanScratch<'s, S, L, (), I, Exec>,
            &'a mut X,
            &'a [P],
            &'a O,
            LentFileLoan<'f, F>,
        ),
    ) -> Self {
        Self::with(owner, scratch, sink, projects, file_project, lent)
    }
}

/// Builds an immutable [`EvalFileView`] bundling file metadata, demand, source, and verdicts.
fn build_eval_file_view<'a>(
    file: &'a ScanFile<'a>,
    demand: &'a FileDemand,
    source_bytes: FileBytes<'a>,
    verdicts: &'a [Verdict],
) -> EvalFileView<'a> {
    EvalFileView {
        file,
        demand,
        source_bytes,
        verdicts,
    }
}

/// Collects screening verdicts from a [`ScreenedFile`] in enabled-rule order.
fn extract_screen_verdicts(screened: &ScreenedFile) -> Vec<Verdict> {
    screened.as_ref().iter().map(|rule| rule.verdict).collect()
}

/// Extracts raw source bytes for a visited file (empty when unreadable or missing).
fn file_source_bytes<'a>(file: &'a ScanFile<'a>) -> FileBytes<'a> {
    match file.read {
        FileRead::Available { bytes, .. } => bytes,
        FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
    }
}

/// Resolves a byte span within `source`, returning [`PlaceBytes`] when in bounds.
fn valid_place_bytes(span: ByteSpan, source: FileBytes<'_>) -> Option<PlaceBytes<'_>> {
    let raw: &[u8] = source.into();
    match usize::try_from(u32::from(span.end)) {
        Ok(end) if end <= raw.len() => Some(PlaceBytes::from(raw)),
        Ok(_) | Err(_) => None,
    }
}

/// Initializes an empty [`PopulatedLayouts`] collection for active phase bookkeeping.
fn empty_populated_layouts<T>() -> PopulatedLayouts<T> {
    PopulatedLayouts {
        tables: BTreeMap::new(),
        partials: FxHashMap::default(),
        visit_projects: Count::from(0_usize),
    }
}

/// Maps a tree [`Place`] into an [`AnswerPlace`], falling back to `(0, 0)` when missing.
fn zero_answer_place() -> AnswerPlace {
    AnswerPlace {
        line: Line::from(0_u32),
        column: LineColumn::from(0_u32),
    }
}

/// Maps a tree [`Place`] into an [`AnswerPlace`], falling back to `(0, 0)` when missing.
fn place_to_answer(place: Place) -> AnswerPlace {
    match place {
        Place::At { line, column } => AnswerPlace { line, column },
        Place::Missing => zero_answer_place(),
    }
}

/// Whether screening skipped evaluating a binding turn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TurnScreening {
    /// Screening skipped the rule.
    Skipped,
    /// Binding remains active for rule evaluation.
    Active,
}

/// Language, binding, and screening state tracked across before/after turn slot releases.
#[derive(Clone, Copy)]
struct TurnReleaseLoc {
    /// Visited file's language classification.
    language: FileLanguage,
    /// Target binding place.
    binding: BindingPlace,
    /// Screening status for this turn.
    screening: TurnScreening,
}

/// Builds a [`TurnReleaseLoc`] from file language, binding place, and screening verdict.
fn turn_release_loc(
    language: FileLanguage,
    binding: BindingPlace,
    verdict: Verdict,
) -> TurnReleaseLoc {
    let screening = if verdict == Verdict::Skip {
        TurnScreening::Skipped
    } else {
        TurnScreening::Active
    };
    TurnReleaseLoc {
        language,
        binding,
        screening,
    }
}

/// Captured rule index, pre-turn certified count, and release location across one rule dispatch.
#[derive(Clone, Copy)]
struct TurnStartInfo {
    /// Enabled rule ordinal for recording fast-path certification.
    idx: Count,
    /// Certified rule counter snapshot before dispatching this rule.
    prev_certified: RuleCount,
    /// Target group/binding metadata for pre- and post-turn frame release.
    loc: TurnReleaseLoc,
}

/// Named relation read parameters resolved for the first active language group.
struct PreparedNamedGroup<'a> {
    /// Language group that owns the primary named read.
    first_key: GroupKey,
    /// Active peer language groups sharing the same named relation results.
    peer_keys: Vec<GroupKey>,
    /// Context passed into `NamedReadServicePort`.
    ctx: NamedReadContext<'a>,
}

impl<S, I, Pass, Dispatch, U, L, X, Exec, P, O, F, A> EvaluationSessionServicePort<A>
    for EvalSessionWriter<
        '_,
        '_,
        '_,
        EvaluationService<Pass, Dispatch, U, I>,
        S,
        L,
        I,
        X,
        Exec,
        P,
        O,
        F,
    >
where
    S: Tables<Answers = A>,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Dispatch: RuleDispatchServicePort<S> + Send + Sync,
    U: UpfrontFillServicePort + Send + Sync,
    L: Locate,
    X: CrossFileSinkServicePort<S, I>,
    Exec: RunServicePort<S>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    F: FactAccess,
{
    fn evaluate_file_body(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<A>,
    ) -> ScanResult {
        let owner = self.owner;
        let source_bytes = file_source_bytes(file);
        let mut session = self.record_project_notes_and_manifest(file, source_bytes);
        let screening = Pass::File::from((
            &owner.pass,
            file,
            session.projects,
            FileLend::from(&mut session.lent),
            &mut *session.scratch,
        ));
        let verdicts = extract_screen_verdicts(&ScreenedFileServicePort::pass(screening, demand));
        let view = build_eval_file_view(file, demand, source_bytes, &verdicts);
        let mut eval_start = Some(owner.instruments.enter(ScanPoint::ScanEvaluation.into()));
        let mut phase = empty_eval_phase_state(Count::from(findings.rules.len()));
        session = session.begin_evaluation_phase(&view, &mut phase, &mut eval_start);
        if phase.runtime.project_err.is_none() && session.scratch.core.is_some() {
            let named_start = owner.instruments.enter(ScanPoint::ScanNamed.into());
            session = session.read_named_for_groups(&view, &mut phase.inputs);
            let absent_shapes = session.absent_named_shapes(demand);
            session = session.finish_named_and_absent(&absent_shapes, &mut phase, named_start);
            session = session.run_group_prefix_passes(&view, &phase.inputs);
            let loop_ctx = EvalLoopContext::from((&view, &phase.inputs)).0;
            for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
                let idx = Count::from(rule_idx);
                let turn =
                    session.begin_rule_turn(&view, &phase.inputs, &mut phase.runtime, idx, enabled);
                session = turn.next.sync_group_for_rule(
                    file.language,
                    enabled,
                    phase.inputs.load_sharing,
                );
                if let Some(turn_core) = session.scratch.core.as_mut() {
                    let locator = &mut turn_core.locator;
                    let mut state = RuleDispatchState {
                        shared: turn_core.shared,
                        groups: &mut turn_core.groups,
                        empty_tree: &turn_core.empty_tree,
                        reader_store: &turn_core.reader_store,
                        group_host_tables: &turn_core.group_host_tables,
                        empty_hosts: &turn_core.empty_hosts,
                        group_batches: &mut phase.runtime.group_batches,
                        next_block: &mut phase.runtime.next_block,
                        queued_frontiers: &mut phase.runtime.queued_frontiers,
                        findings,
                        counters: &mut phase.runtime.counters,
                    };
                    let mut locate = |span: ByteSpan, source: FileBytes<'_>| {
                        valid_place_bytes(span, source).map_or_else(zero_answer_place, |bytes| {
                            place_to_answer(locator.locator.place_of(bytes, span.start))
                        })
                    };
                    RuleTurnServicePort::evaluate_enabled_rule(
                        Dispatch::Turn::from((
                            &owner.dispatch,
                            &loop_ctx,
                            &mut session.lent,
                            &mut state,
                            &mut locate,
                        )),
                        idx,
                        enabled,
                    );
                }
                session = session.finish_rule_turn(
                    turn.value,
                    phase.inputs.canonical_order,
                    &mut phase.runtime,
                );
            }
            let carry_keys = session.non_empty_carry_keys(&phase.runtime.group_batches);
            session = session.carry_and_flush_groups(&view, &carry_keys, &mut phase);
        }
        let EvalStep {
            next: session,
            value: failed_by_group,
        } = session.finish_carry_and_reset(&mut phase.runtime);
        session.finalize_file_evaluation(
            &view,
            &phase.runtime,
            &failed_by_group,
            findings,
            eval_start,
        )
    }
}

impl<'l, 'f, F> From<&'l mut LentFileLoan<'f, F>> for FileLend<'l, 'f, F> {
    fn from(loan: &'l mut LentFileLoan<'f, F>) -> Self {
        match loan {
            LentFileLoan::Lent(lf) => Self::Lent(LentWalk {
                source: lf.source,
                tree: lf.tree,
                words: lf.words,
                fact_words: lf.fact_words,
                named_words: lf.named_words,
                fields: lf.fields,
                completeness: lf.completeness,
                notes: lf.notes,
                facts: lf.facts,
                symbols: lf.symbols,
            }),
            LentFileLoan::Absent => Self::NotLent,
        }
    }
}

/// Initializes an empty [`EvalPhaseState`] with pre-seeded finding offset.
fn empty_eval_phase_state<Table>(first_finding_idx: Count) -> EvalPhaseState<Table> {
    EvalPhaseState {
        inputs: EvalPhaseInputs {
            group_keys: Vec::new(),
            syntax_rejected: Presence::Absent,
            language_name: LanguageName::from(String::new()),
            initial_refusals: FxHashMap::default(),
            populated: empty_populated_layouts(),
            group_named: BTreeMap::new(),
            load_sharing: LoadSharing::Single,
            canonical_order: BindingOrder::NonCanonical,
        },
        runtime: EvalPhaseRuntime {
            counters: ScanCounters::default(),
            first_finding_idx,
            project_err: None,
            group_batches: BTreeMap::new(),
            next_block: CarriedBlock::from(0_u32),
            queued_frontiers: QueuedFrontiers::default(),
            certified_rules: FxHashSet::default(),
            next_unreleased: Vec::new(),
        },
    }
}

impl<Owner, S, L, I, X, Exec, P, O, F>
    EvalSessionWriter<'_, '_, '_, Owner, S, L, I, X, Exec, P, O, F>
where
    S: Tables,
    I: Instruments,
    Owner: EvaluationServicePort<S, I>,
    L: Locate,
    X: CrossFileSinkServicePort<S, I>,
    Exec: RunServicePort<S>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    F: FactAccess,
{
    /// Computes absent named relation shapes when any absent named schemas are requested.
    fn absent_named_shapes(&self, demand: &FileDemand) -> Vec<NamedRelationShape> {
        if demand.absent_named.is_empty() {
            Vec::new()
        } else {
            self.named_shapes(&demand.absent_named)
        }
    }

    /// Computes table shapes for a slice of file-declared named relation schemas.
    fn named_shapes(&self, schemas: &[&FileRelation]) -> Vec<NamedRelationShape> {
        let relations = self.owner.upfront().words().relations();
        schemas
            .iter()
            .map(|schema| NamedRelationShape {
                relation: RelationName::from(<&str>::from(schema.name).to_owned()),
                shape: relations.named_shape(schema),
            })
            .collect()
    }

    /// Reads named relations for the first matching group and copies them into peer groups.
    fn read_named_for_groups(
        self,
        view: &EvalFileView<'_>,
        inputs: &mut EvalPhaseInputs<S::Table>,
    ) -> Self {
        let mut this = self;
        let relations = this.owner.upfront().words().relations();
        let Some(prep) = this.prepare_named_read(view, &inputs.group_keys, &inputs.language_name)
        else {
            return this;
        };
        if let (LentFileLoan::Lent(lent_file), Some(core)) =
            (&mut this.lent, this.scratch.core.as_mut())
            && let Some(first_group) = core.groups.get_mut(&prep.first_key)
        {
            let mut buffers = NamedReadBuffers {
                named_words: lent_file.named_words,
                run_words: &mut first_group.dictionary,
                reserved: &first_group.reserved,
                named_cache: &mut first_group.named_word_cache,
            };
            let first_res = <<<Owner::Upfront as UpfrontFillServicePort>::Words as FileInputsServicePort>::Relations as FileRelationsServicePort>::Named::from((
                relations,
                &mut first_group.buffers.writes(),
                &mut *lent_file.facts,
            ))
            .read_named_tables(&prep.ctx, &mut buffers);
            let _old = inputs.group_named.insert(prep.first_key, first_res);
            this = this.copy_named_results_to_peers(&prep, &mut inputs.group_named);
        }
        this
    }

    /// Copies read named tables, errors, and partials from `prep.first_key` into peer language groups.
    fn copy_named_results_to_peers(
        self,
        prep: &PreparedNamedGroup<'_>,
        group_named: &mut BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    ) -> Self {
        if prep.peer_keys.is_empty() {
            return self;
        }
        let relations = self.owner.upfront().words().relations();
        let shapes: FxHashMap<RelationName, Shape> = self
            .named_shapes(prep.ctx.schemas)
            .into_iter()
            .map(|item| (item.relation, item.shape))
            .collect();
        let Some(core) = self.scratch.core.as_mut() else {
            return self;
        };
        let first_key = prep.first_key;
        let src_absent = core
            .shared
            .groups
            .0
            .get(&first_key)
            .map_or(AbsentWord::Missing, |group| group.absent);
        for &peer_key in &prep.peer_keys {
            let Some(mut peer_group) = core.groups.remove(&peer_key) else {
                continue;
            };
            if let (Some(src_group), Some(src_res)) =
                (core.groups.get(&first_key), group_named.get(&first_key))
            {
                let dst_absent = core
                    .shared
                    .groups
                    .0
                    .get(&peer_key)
                    .map_or(AbsentWord::Missing, |group| group.absent);
                let mut copied = NamedReadResult {
                    tables: Vec::with_capacity(src_res.tables.len()),
                    errors: src_res
                        .errors
                        .iter()
                        .map(|entry| NamedEntry {
                            relation: entry.relation.clone(),
                            value: entry.value.clone(),
                        })
                        .collect(),
                    partials: src_res
                        .partials
                        .iter()
                        .map(|entry| NamedEntry {
                            relation: entry.relation.clone(),
                            value: entry.value.clone(),
                        })
                        .collect(),
                };
                for entry in &src_res.tables {
                    if let Some(shape) = shapes.get(&entry.relation) {
                        let copy = GroupTableCopy {
                            src_table: &entry.value,
                            shape,
                            src_dict: &src_group.dictionary,
                            src_absent,
                            dst_absent,
                        };
                        let table = <<<Owner::Upfront as UpfrontFillServicePort>::Words as FileInputsServicePort>::Relations as FileRelationsServicePort>::Copy::from((
                            relations,
                            &mut peer_group.buffers.writes(),
                            &core.reader_store,
                        ))
                        .copy_table_across_groups(&copy, &mut peer_group.dictionary);
                        copied.tables.push(NamedEntry {
                            relation: entry.relation.clone(),
                            value: table,
                        });
                    }
                }
                let _old_peer = group_named.insert(peer_key, copied);
            }
            let _restored = core.groups.insert(peer_key, peer_group);
        }
        self
    }

    /// Synchronizes a shared group's fact cache before evaluating `enabled` under multi-load sharing.
    fn sync_group_for_rule(
        self,
        language: FileLanguage,
        enabled: &EnabledRule,
        load_sharing: LoadSharing,
    ) -> Self {
        if load_sharing != LoadSharing::Multiple {
            return self;
        }
        let Some(core) = self.scratch.core.as_mut() else {
            return self;
        };
        let Some(spec) = core.shared.bindings.get(usize::from(enabled.binding.0)) else {
            return self;
        };
        let key = GroupKey {
            load: spec.load,
            language,
        };
        GroupSyncServicePort::sync_group_fact_cache(
            <Owner::Upfront as UpfrontFillServicePort>::Sync::from((
                self.owner.upfront(),
                core.shared,
                &core.reader_store,
                &mut core.groups,
            )),
            key,
        );
        self
    }

    /// Returns group keys whose staged carry batch is non-empty.
    fn non_empty_carry_keys(
        &self,
        group_batches: &BTreeMap<GroupKey, CarryBatch<S::Table>>,
    ) -> Vec<GroupKey> {
        let origins = self.owner.dispatch().origins();
        group_batches
            .iter()
            .filter_map(|(&key, batch)| {
                (origins.population(batch) != BatchPopulation::Empty).then_some(key)
            })
            .collect()
    }

    /// Releases newly materialized (`Owned`) carried tables after frontiers have streamed.
    fn release_carried_batches(self, batches: BTreeMap<GroupKey, CarryBatch<S::Table>>) -> Self {
        let Some(core) = self.scratch.core.as_mut() else {
            return self;
        };
        let origins = self.owner.dispatch().origins();
        for (key, batch) in batches {
            if let Some(worker_group) = core.groups.get_mut(&key) {
                let mut writes = worker_group.buffers.writes();
                <<Owner::Dispatch as RuleDispatchServicePort<S>>::Origins as CrossingOriginsServicePort>::Tables::from((
                    origins,
                    &core.reader_store,
                    &mut writes,
                ))
                .release_owned(batch);
            }
        }
        self
    }

    /// Releases per-file tables, resets caches and operator buffers, and records failed relations.
    fn reset_group_file_state(
        self,
        counters: &mut ScanCounters,
    ) -> EvalStep<Self, FxHashMap<GroupKey, Vec<Relation>>> {
        let mut failed_by_group = FxHashMap::default();
        if let Some(core) = self.scratch.core.as_mut() {
            let words = self.owner.upfront().words();
            let relations = words.relations();
            for (&key, worker_group) in &mut core.groups {
                if LazyFillState::from(&worker_group.fact_cache) == LazyFillState::Failed {
                    let failed = FailedRelations::from(&worker_group.fact_cache).0;
                    if !failed.is_empty() {
                        let _old = failed_by_group.insert(key, failed);
                    }
                }
                *counters += worker_group.buffers.counts();
                <<Owner::Upfront as UpfrontFillServicePort>::Words as FileInputsServicePort>::Reset::from((
                    words,
                    &mut worker_group.buffers.writes(),
                ))
                .release_all(&mut worker_group.fact_cache);
                let mut cleanup = <<Owner::Pass as ScreeningPassServicePort<I>>::Screen as ScreenServicePort>::Cleanup::from((
                    self.owner.pass().screen(),
                    &mut worker_group.screen_scratch,
                ));
                let base_count = TextCount::from(worker_group.dictionary.as_ref());
                if worker_group.lines_interned == Presence::Present
                    || TextCount::from(&worker_group.dictionary) > base_count
                {
                    relations.dictionaries().clear(&mut worker_group.dictionary);
                    relations.clear_all(&mut worker_group.file_word_cache);
                    relations.clear_all(&mut worker_group.named_word_cache);
                    cleanup.clear_ephemeral_words(base_count);
                    worker_group.lines_interned = Presence::Absent;
                } else {
                    relations.clear_file(&mut worker_group.file_word_cache);
                    relations.clear_file(&mut worker_group.named_word_cache);
                }
                cleanup.end_file_and_shrink();
                worker_group.buffers.ended();
            }
        }
        EvalStep {
            next: self,
            value: failed_by_group,
        }
    }

    /// Releases newly materialized carried batches and resets per-group file state on `core`.
    fn finish_carry_and_reset(
        self,
        runtime: &mut EvalPhaseRuntime<S::Table>,
    ) -> EvalStep<Self, FxHashMap<GroupKey, Vec<Relation>>> {
        let batches = core::mem::take(&mut runtime.group_batches);
        if self.scratch.core.is_none() {
            return EvalStep {
                next: self,
                value: FxHashMap::default(),
            };
        }
        self.release_carried_batches(batches)
            .reset_group_file_state(&mut runtime.counters)
    }

    /// Executes the fused single-pass syntax prefix pass once per prepared group on whole-parse files.
    fn run_group_prefix_passes(
        self,
        view: &EvalFileView<'_>,
        inputs: &EvalPhaseInputs<S::Table>,
    ) -> Self {
        let mut this = self;
        if inputs.syntax_rejected == Presence::Present
            || !matches!(this.lent, LentFileLoan::Lent(_))
        {
            return this;
        }
        let Some(core) = this.scratch.core.as_mut() else {
            return this;
        };
        let mut any_matchers = Presence::Absent;
        let shared = core.shared;
        for (key, worker_group) in &mut core.groups {
            if key.language != view.file.language {
                continue;
            }
            if let Some(group) = shared.groups.0.get(key)
                && worker_group
                    .buffers
                    .prefix()
                    .has_matchers(BoundPlanView::from(&group.bound).0)
                    == Presence::Present
            {
                worker_group.buffers.selection()(|_| NativeExtent::Own).begin_active_selection();
                any_matchers = Presence::Present;
            }
        }
        if any_matchers == Presence::Absent {
            return this;
        }
        let loop_ctx = EvalLoopContext::from((view, inputs)).0;
        this = this.activate_surviving_prefix_roots(&loop_ctx);
        let LentFileLoan::Lent(lent_file) = &this.lent else {
            return this;
        };
        let Some(active_core) = this.scratch.core.as_mut() else {
            return this;
        };
        let frozen = active_core.shared;
        for (key, worker_group) in &mut active_core.groups {
            if key.language != view.file.language {
                continue;
            }
            let Some(group) = frozen.groups.0.get(key) else {
                continue;
            };
            let plan = BoundPlanView::from(&group.bound).0;
            if worker_group.buffers.prefix().has_matchers(plan) == Presence::Absent {
                continue;
            }
            let fact_cache = &worker_group.fact_cache;
            let selection = worker_group.buffers.selection()(|rel| {
                resolve_prefix_native_extent(
                    &group.bound,
                    &group.walk,
                    &frozen.catalog,
                    fact_cache,
                    rel,
                )
            });
            selection.execute_active_pass(
                plan,
                &PrefixPassInput {
                    tree: lent_file.tree,
                    source: OpenFileBytes::from(<&[u8]>::from(view.source_bytes)),
                    kind_words: group.kind_words.as_ref(),
                    field_words: group.fixed_field_words.as_ref(),
                    text_kinds: &group.text_kinds,
                },
            );
        }
        this
    }

    /// Records file notes and manifest text into `self.sink` when requested for cross-file state.
    fn record_project_notes_and_manifest(
        self,
        file: &ScanFile<'_>,
        source_bytes: FileBytes<'_>,
    ) -> Self {
        let this = self;
        if let ProjectNotes::Wanted { manifest } = file.project {
            if let FileLanguage::Claimed(lang_num) = file.language {
                let notes = match &this.lent {
                    LentFileLoan::Lent(lent_file) => lent_file.notes.clone(),
                    LentFileLoan::Absent => Bytes::default(),
                };
                CrossFileSinkServicePort::notes(this.sink, file.file, lang_num, notes);
            }
            let raw_bytes: &[u8] = source_bytes.into();
            if manifest == ManifestRole::Manifest
                && matches!(file.read, FileRead::Available { .. })
                && let Ok(text) = core::str::from_utf8(raw_bytes)
            {
                CrossFileSinkServicePort::manifest(
                    this.sink,
                    file.file,
                    ManifestText::from(text.to_owned()),
                );
            }
        }
        this
    }

    /// Resolves the producing language name for `language` from the frozen scan state.
    fn resolve_active_language_name(&self, language: FileLanguage) -> LanguageName {
        let Some(core) = self.scratch.core.as_ref() else {
            return LanguageName::from(String::new());
        };
        match language {
            FileLanguage::Claimed(lang_num) => core
                .shared
                .vocabularies
                .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
                .map_or_else(
                    || LanguageName::from(String::new()),
                    |vocab| vocab.name.clone(),
                ),
            FileLanguage::Unclaimed => LanguageName::from(String::new()),
        }
    }

    /// Collects all active group keys matching `language`.
    fn language_group_keys(&self, language: FileLanguage) -> Vec<GroupKey> {
        let Some(core) = self.scratch.core.as_ref() else {
            return Vec::new();
        };
        core.groups
            .keys()
            .copied()
            .filter(|key| key.language == language)
            .collect()
    }

    /// Releases expired frame slots for one group binding turn when in canonical order.
    fn release_core_binding_turn(
        self,
        canonical_order: BindingOrder,
        loc: TurnReleaseLoc,
        phase: ReleasePhase,
        next_unreleased: &mut Vec<GroupTurnCursor>,
    ) -> Self {
        let Some(core) = self.scratch.core.as_mut() else {
            return self;
        };
        let shared = core.shared;
        if canonical_order != BindingOrder::Canonical || loc.screening == TurnScreening::Skipped {
            return self;
        }
        let Some(spec) = shared.bindings.get(usize::from(loc.binding.0)) else {
            return self;
        };
        let key = GroupKey {
            load: spec.load,
            language: loc.language,
        };
        let (Some(group), Some(worker_group)) =
            (shared.groups.0.get(&key), core.groups.get_mut(&key))
        else {
            return self;
        };
        let Some(&binding_num) = group.place_to_binding.get(&loc.binding) else {
            return self;
        };
        let ordinal = usize::from(binding_num.0);
        let target = match phase {
            ReleasePhase::BeforeBinding => {
                let Some(prev) = ordinal.checked_sub(1_usize) else {
                    return self;
                };
                prev
            }
            ReleasePhase::AfterBinding => ordinal,
        };
        let schedule = &group.release_schedule;
        if schedule.offsets.is_empty() {
            return self;
        }
        let turn = ReleaseTurn(target);
        let start_turn = if let Some(entry) = next_unreleased
            .iter_mut()
            .find(|cursor| cursor.group == key)
        {
            let prev = entry.turn.0;
            if turn.0 < prev {
                return self;
            }
            entry.turn = ReleaseTurn(turn.0 + 1_usize);
            prev
        } else {
            next_unreleased.push(GroupTurnCursor {
                group: key,
                turn: ReleaseTurn(turn.0 + 1_usize),
            });
            0_usize
        };
        if let (Some(&lo), Some(&hi)) = (
            schedule.offsets.get(start_turn),
            schedule.offsets.get(turn.0 + 1_usize),
        ) && lo < hi
            && let Some(slice) = schedule.nodes.get(lo.0..hi.0)
        {
            worker_group.buffers.release_frame_nodes(slice);
        }
        self
    }

    /// Prepares pre-turn frame slot release and captures the starting certified rule counter.
    fn begin_rule_turn(
        self,
        view: &EvalFileView<'_>,
        inputs: &EvalPhaseInputs<S::Table>,
        runtime: &mut EvalPhaseRuntime<S::Table>,
        idx: Count,
        enabled: &EnabledRule,
    ) -> EvalStep<Self, TurnStartInfo> {
        let loc = turn_release_loc(
            view.file.language,
            enabled.binding,
            Verdict::from((view.verdicts, idx)),
        );
        let next = self.release_core_binding_turn(
            inputs.canonical_order,
            loc,
            ReleasePhase::BeforeBinding,
            &mut runtime.next_unreleased,
        );
        let value = TurnStartInfo {
            idx,
            prev_certified: runtime.counters.certified,
            loc,
        };
        EvalStep { next, value }
    }

    /// Records fast-path certification and releases post-turn frame slots on the active core.
    fn finish_rule_turn(
        self,
        started: TurnStartInfo,
        canonical_order: BindingOrder,
        runtime: &mut EvalPhaseRuntime<S::Table>,
    ) -> Self {
        if runtime.counters.certified != started.prev_certified {
            let _inserted = runtime.certified_rules.insert(started.idx);
        }
        self.release_core_binding_turn(
            canonical_order,
            started.loc,
            ReleasePhase::AfterBinding,
            &mut runtime.next_unreleased,
        )
    }

    /// Opens worker core, populates project layouts, advances file locator, and applies coloring.
    ///
    /// Closes `eval_start` early when no worker core is opened or project layout loading fails.
    fn begin_evaluation_phase(
        self,
        view: &EvalFileView<'_>,
        phase: &mut EvalPhaseState<S::Table>,
        eval_start: &mut Option<I::Start>,
    ) -> Self {
        let mut this = self;
        let lent_present = matches!(this.lent, LentFileLoan::Lent(_));
        phase.runtime.counters.files_lent = Count::from(usize::from(lent_present));
        let instruments = this.owner.instruments();
        let Some(core) = this.scratch.core.as_mut() else {
            if let Some(token) = eval_start.take() {
                instruments.leave(token, &[]);
            }
            return this;
        };
        phase.runtime.counters.distinct_pairs = core.last_distinct_pairs;
        phase.runtime.counters.literal_positions = core.last_literal_positions;
        let syntax_rejected = if matches!(
            &this.lent,
            LentFileLoan::Lent(lf) if lf.completeness.syntax == SyntaxCompleteness::Incomplete
        ) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let group_keys = this.language_group_keys(view.file.language);
        let language_name = this.resolve_active_language_name(view.file.language);
        let initial_refusals: FxHashMap<Count, FileRefusal> = view
            .demand
            .initial_refusals
            .iter()
            .map(|item| (item.rule_index, item.refusal.clone()))
            .collect();
        let proj_start = instruments.enter(ScanPoint::ScanProjectTables.into());
        let populated =
            match this.populate_project_layouts(view.file, view.verdicts, &initial_refusals) {
                EvalResult::Ok { next, value } => {
                    this = next;
                    value
                }
                EvalResult::Err { next, error } => {
                    instruments.leave(proj_start, &[]);
                    if let Some(token) = eval_start.take() {
                        instruments.leave(token, &[]);
                    }
                    phase.runtime.project_err = Some(error);
                    return next;
                }
            };
        phase.runtime.counters.visit_projects = populated.visit_projects;
        instruments.leave(proj_start, &[]);
        this = this.advance_next_file_locator();
        let (load_sharing, canonical_order) = match this.scratch.core.as_ref() {
            Some(ready_core) => {
                let sharing = if ready_core
                    .groups
                    .keys()
                    .filter(|key| key.language == view.file.language)
                    .count()
                    > SINGLE_LOAD_GROUP_LIMIT
                {
                    LoadSharing::Multiple
                } else {
                    LoadSharing::Single
                };
                let order = is_canonical_binding_order(
                    view.file.rules.rules,
                    view.file.language,
                    ready_core.shared,
                );
                (sharing, order)
            }
            None => (LoadSharing::Single, BindingOrder::NonCanonical),
        };
        this = this.apply_group_coloring(view.file.language, canonical_order);
        phase.inputs.group_keys = group_keys;
        phase.inputs.syntax_rejected = syntax_rejected;
        phase.inputs.language_name = language_name;
        phase.inputs.initial_refusals = initial_refusals;
        phase.inputs.populated = populated;
        phase.inputs.load_sharing = load_sharing;
        phase.inputs.canonical_order = canonical_order;
        this
    }

    /// Resolves named context and peer keys when the current lent file demands named relation reads.
    fn prepare_named_read<'n>(
        &self,
        view: &'n EvalFileView<'n>,
        group_keys: &[GroupKey],
        language_name: &'n LanguageName,
    ) -> Option<PreparedNamedGroup<'n>> {
        if view.demand.named.is_empty() {
            return None;
        }
        let &first_key = group_keys.first()?;
        let LentFileLoan::Lent(lent_file) = &self.lent else {
            return None;
        };
        let raw_bytes: &[u8] = view.source_bytes.into();
        let peer_keys = group_keys
            .get(1_usize..)
            .map(<[GroupKey]>::to_vec)
            .unwrap_or_default();
        Some(PreparedNamedGroup {
            first_key,
            peer_keys,
            ctx: NamedReadContext {
                language: language_name,
                schemas: &view.demand.named,
                bounds: ExtentBounds {
                    home: view.file.file,
                    elements: Count::from(usize::from(FileSummary::from(lent_file.tree).elements)),
                    bytes: Count::from(raw_bytes.len()),
                },
            },
        })
    }

    /// Populates empty named relation tables for relations absent from the current language schema.
    fn fill_absent_named_tables(
        self,
        matching_keys: &[GroupKey],
        absent_shapes: &[NamedRelationShape],
        group_named: &mut BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    ) -> Self {
        if let Some(core) = self.scratch.core.as_mut() {
            for &key in matching_keys {
                if let Some(group) = core.groups.get_mut(&key) {
                    let entry = group_named.entry(key).or_default();
                    for item in absent_shapes {
                        let prepared = group.buffers.writes().prepare(&item.shape);
                        let empty = group
                            .buffers
                            .writes()
                            .write(&prepared, RowCount::from(0_usize))
                            .finish();
                        entry.tables.push(NamedEntry {
                            relation: item.relation.clone(),
                            value: empty,
                        });
                    }
                }
            }
        }
        self
    }

    /// Advances the per-worker file locator under the `ScanNextFile` measurement window.
    fn advance_next_file_locator(self) -> Self {
        let instruments = self.owner.instruments();
        let next_start = instruments.enter(ScanPoint::ScanNextFile.into());
        if let Some(core) = self.scratch.core.as_mut() {
            core.locator.locator.next_file();
        }
        instruments.leave(next_start, &[]);
        self
    }

    /// Releases already-populated project tables back to their owning group buffers.
    fn release_populated_tables(
        self,
        tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<S::Table>>>,
    ) -> Self {
        if let Some(core) = self.scratch.core.as_mut() {
            for (table_key, rel_entries) in tables {
                if let Some(worker_group) = core.groups.get_mut(&table_key.group) {
                    for entry in rel_entries {
                        worker_group.buffers.writes().release(entry.value);
                    }
                }
            }
        }
        self
    }

    /// Releases named relation tables back to their owning group buffers.
    fn release_named_tables(
        self,
        group_named: BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    ) -> Self {
        if let Some(core) = self.scratch.core.as_mut() {
            for (key, named_res) in group_named {
                if let Some(worker_group) = core.groups.get_mut(&key) {
                    for entry in named_res.tables {
                        worker_group.buffers.writes().release(entry.value);
                    }
                }
            }
        }
        self
    }

    /// Streams one group's carried tables into `self.sink`, recording any table refusal by group.
    fn carry_group_batch(
        self,
        key: GroupKey,
        batch: &CarryBatch<S::Table>,
        file_id: FileId,
        language: FileLanguage,
        carry_refusals: &mut FxHashMap<GroupKey, FileRefusal>,
    ) -> Self {
        if let Some(core) = self.scratch.core.as_mut()
            && let (Some(group), Some(worker_group)) =
                (core.shared.groups.0.get(&key), core.groups.get_mut(&key))
        {
            let tables = batch.staged.iter().map(|entry| CarryTable {
                block: entry.block,
                table: &entry.table,
                retained: &entry.retained,
            });
            let source = CarrySource {
                paths: core.shared.paths,
                symbols: &worker_group.dictionary,
                reserved: &group.reserved_ids,
                absent: group.absent,
                language,
            };
            if let Err(table_err) =
                X::Writer::from((&mut *self.sink, worker_group.buffers.writes()))
                    .carry(source, file_id, tables)
            {
                let _old = carry_refusals.insert(key, FileRefusal::Table(table_err));
            }
        }
        self
    }

    /// Emits queued cut frontiers through `self.sink`, substituting any carry refusal per group.
    fn flush_queued_frontiers(
        self,
        file_id: FileId,
        queued_frontiers: &[QueuedFrontier],
        carry_refusals: &FxHashMap<GroupKey, FileRefusal>,
    ) -> Self {
        for queued in queued_frontiers {
            let group_refusal = match queued.group {
                FrontierScope::Unscoped => None,
                FrontierScope::Group(key) => carry_refusals.get(&key),
            };
            let part = if let Some(refusal) = group_refusal {
                CutFrontier::Refused(refusal)
            } else {
                match &queued.kind {
                    QueuedFrontierKind::Rows { inputs, partial } => {
                        CutFrontier::Rows { inputs, partial }
                    }
                    QueuedFrontierKind::Empty { partial } => CutFrontier::Empty { partial },
                    QueuedFrontierKind::SyntaxRejected => CutFrontier::SyntaxRejected,
                    QueuedFrontierKind::Refused(refusal) => CutFrontier::Refused(refusal),
                }
            };
            self.sink
                .frontier(file_id, queued.binding, queued.request, part);
        }
        self
    }

    /// Fills absent named relation tables and ends `named_start`.
    fn finish_named_and_absent(
        self,
        absent_shapes: &[NamedRelationShape],
        phase: &mut EvalPhaseState<S::Table>,
        named_start: I::Start,
    ) -> Self {
        let mut this = self;
        if !absent_shapes.is_empty() {
            let group_keys = core::mem::take(&mut phase.inputs.group_keys);
            this = this.fill_absent_named_tables(
                &group_keys,
                absent_shapes,
                &mut phase.inputs.group_named,
            );
            phase.inputs.group_keys = group_keys;
        }
        this.owner.instruments().leave(named_start, &[]);
        this
    }

    /// Streams non-empty carried batches, flushes frontiers, and releases populated/named tables.
    fn carry_and_flush_groups(
        self,
        view: &EvalFileView<'_>,
        carry_keys: &[GroupKey],
        phase: &mut EvalPhaseState<S::Table>,
    ) -> Self {
        let mut this = self;
        let mut carry_refusals = FxHashMap::default();
        for &key in carry_keys {
            if let Some(batch) = phase.runtime.group_batches.get(&key) {
                this = this.carry_group_batch(
                    key,
                    batch,
                    view.file.file,
                    view.file.language,
                    &mut carry_refusals,
                );
            }
        }
        this = this.flush_queued_frontiers(
            view.file.file,
            &phase.runtime.queued_frontiers.0,
            &carry_refusals,
        );
        let populated_tables = core::mem::take(&mut phase.inputs.populated.tables);
        let group_named = core::mem::take(&mut phase.inputs.group_named);
        this.release_populated_tables(populated_tables)
            .release_named_tables(group_named)
    }

    /// Shrinks reusable buffers, applies scoped lazy-fill failures, and closes the evaluation timer.
    fn finalize_file_evaluation<A>(
        self,
        view: &EvalFileView<'_>,
        runtime: &EvalPhaseRuntime<S::Table>,
        failed_by_group: &FxHashMap<GroupKey, Vec<Relation>>,
        findings: &mut FileAnswers<A>,
        eval_start: Option<I::Start>,
    ) -> ScanResult
    where
        S: Tables<Answers = A>,
    {
        let this = self.shrink_core_word_buffers();
        if let Some(err) = &runtime.project_err {
            return ScanResult {
                counters: runtime.counters,
                status: Err(ScanError::ProjectTables(err.clone())),
            };
        }
        if let Some(core) = this.scratch.core.as_ref() {
            apply_scoped_lazy_failures(
                failed_by_group,
                view.file.language,
                view.file.rules.rules,
                &runtime.certified_rules,
                core.shared,
                findings,
                runtime.first_finding_idx,
            );
        }
        if let Some(token) = eval_start {
            this.owner.instruments().leave(token, &[]);
        }
        ScanResult {
            counters: runtime.counters,
            status: Ok(()),
        }
    }

    /// Clears and caps reusable core word buffers at the end of a file visit.
    fn shrink_core_word_buffers(self) -> Self {
        if let Some(core) = self.scratch.core.as_mut() {
            core.position_words.0.clear();
            if core.position_words.0.capacity() > SOFT_CAP_POSITION_WORDS {
                core.position_words.0.shrink_to(SOFT_CAP_POSITION_WORDS);
            }
            if let Cow::Owned(field_words) = &mut core.file_field_words.0 {
                field_words.clear();
                if field_words.capacity() > SOFT_CAP_FILE_FIELD_WORDS {
                    field_words.shrink_to(SOFT_CAP_FILE_FIELD_WORDS);
                }
            }
        }
        self
    }

    /// Populates each live `(group, layout)` pair once per file visit, propagating any `FileRefusal`.
    fn populate_project_layouts(
        self,
        file: &ScanFile<'_>,
        verdicts: &[Verdict],
        initial_refusals: &FxHashMap<Count, FileRefusal>,
    ) -> EvalResult<Self, PopulatedLayouts<S::Table>> {
        let mut this = self;
        let mut tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<S::Table>>> = BTreeMap::new();
        let mut partials: FxHashMap<GroupLayoutKey, Vec<PartialRead>> = FxHashMap::default();
        let mut visit_projects = 0_usize;

        for (rule_idx, enabled) in file.rules.rules.iter().enumerate() {
            if initial_refusals.contains_key(&Count::from(rule_idx))
                || verdicts.get(rule_idx).copied() == Some(Verdict::Skip)
            {
                continue;
            }
            let Some(core) = this.scratch.core.as_ref() else {
                break;
            };
            let Some(spec) = core.shared.bindings.get(usize::from(enabled.binding.0)) else {
                continue;
            };
            let BindingLayout::Selected(layout_idx) = spec.layout else {
                continue;
            };
            let key = GroupKey {
                load: spec.load,
                language: file.language,
            };
            let table_key = GroupLayoutKey {
                group: key,
                layout: layout_idx,
            };
            if tables.contains_key(&table_key)
                || usize::from(layout_idx) >= this.projects.len()
                || !core.groups.contains_key(&key)
            {
                continue;
            }
            let loaded_layout = match this.populate_single_layout(file, table_key, layout_idx) {
                EvalResult::Ok { next, value } => {
                    this = next;
                    value
                }
                EvalResult::Err { next, error } => {
                    let next = next.release_populated_tables(tables);
                    return EvalResult::Err { next, error };
                }
            };
            visit_projects =
                visit_projects.saturating_add(usize::from(loaded_layout.visit_projects));
            let _old_partial = partials.insert(table_key, loaded_layout.partial);
            let _old_tables = tables.insert(table_key, loaded_layout.tables);
        }

        EvalResult::Ok {
            next: this,
            value: PopulatedLayouts {
                tables,
                partials,
                visit_projects: Count::from(visit_projects),
            },
        }
    }

    /// Reads, validates, and binds project tables for one `(group, layout)` entry.
    fn populate_single_layout(
        self,
        file: &ScanFile<'_>,
        table_key: GroupLayoutKey,
        layout_idx: Count,
    ) -> EvalResult<Self, LayoutFill<S::Table>> {
        let this = self;
        let Some(project_tables) = this.projects.get(usize::from(layout_idx)) else {
            return EvalResult::Ok {
                next: this,
                value: LayoutFill {
                    tables: Vec::new(),
                    partial: Vec::new(),
                    visit_projects: Count::from(0_usize),
                },
            };
        };
        let Some(core) = this.scratch.core.as_mut() else {
            return EvalResult::Ok {
                next: this,
                value: LayoutFill {
                    tables: Vec::new(),
                    partial: Vec::new(),
                    visit_projects: Count::from(0_usize),
                },
            };
        };
        let catalog = &core.shared.catalog;
        let Some(worker_group) = core.groups.get_mut(&table_key.group) else {
            return EvalResult::Ok {
                next: this,
                value: LayoutFill {
                    tables: Vec::new(),
                    partial: Vec::new(),
                    visit_projects: Count::from(0_usize),
                },
            };
        };
        let wanted: Vec<Relation> = catalog
            .all
            .iter()
            .copied()
            .filter(|&rel| CatalogView::from((catalog, rel)).scope == RowScope::Project)
            .collect();
        let mut fillers = Vec::with_capacity(wanted.len());
        for &rel in &wanted {
            let Some(shape) = CapturedShape::from((catalog, rel)).0 else {
                continue;
            };
            let prepared = worker_group.buffers.writes().prepare(shape);
            fillers.push(worker_group.buffers.writes().write_filled(&prepared));
        }
        let default_notes = Bytes::default();
        let notes = match &this.lent {
            LentFileLoan::Lent(lent_file) => lent_file.notes,
            LentFileLoan::Absent => &default_notes,
        };
        let read_res = match P::File::from((project_tables, (this.file_project, &mut *fillers)))
            .file_tables(FileTablesRequest {
                file: file.file,
                path: file.path,
                notes,
                language: file.language,
                wanted: &wanted,
                words: &mut worker_group.dictionary,
            }) {
            Ok(res) => res,
            Err(error) => return EvalResult::Err { next: this, error },
        };
        let mut tables_list = Vec::with_capacity(wanted.len());
        for (rel, filler) in wanted.into_iter().zip(fillers) {
            let rel_name = CapturedName::from((catalog, rel))
                .0
                .unwrap_or_else(|| RelationName::from(String::new()));
            match filler.filled() {
                Ok(validated) => {
                    let table = (*worker_group.buffers).as_ref().bound(&validated);
                    tables_list.push(NamedEntry {
                        relation: rel_name,
                        value: table,
                    });
                }
                Err(error) => {
                    for entry in tables_list {
                        worker_group.buffers.writes().release(entry.value);
                    }
                    return EvalResult::Err {
                        next: this,
                        error: FileRefusal::Fill {
                            relation: rel_name,
                            error,
                        },
                    };
                }
            }
        }
        EvalResult::Ok {
            next: this,
            value: LayoutFill {
                tables: tables_list,
                partial: read_res.partial,
                visit_projects: read_res.visit_projects,
            },
        }
    }

    /// Activates syntax prefix roots for every non-skipped, partial-free rule on the open file.
    fn activate_surviving_prefix_roots(self, loop_ctx: &RuleLoopContext<'_, S>) -> Self {
        let this = self;
        let Some(core) = this.scratch.core.as_mut() else {
            return this;
        };
        let shared = core.shared;
        for (rule_idx, enabled) in loop_ctx.file.rules.rules.iter().enumerate() {
            if loop_ctx
                .initial_refusals
                .contains_key(&Count::from(rule_idx))
            {
                continue;
            }
            let verdict = Verdict::from((loop_ctx.verdicts, Count::from(rule_idx)));
            if verdict == Verdict::Skip {
                continue;
            }
            let Some(spec) = shared.bindings.get(usize::from(enabled.binding.0)) else {
                continue;
            };
            let key = GroupKey {
                load: spec.load,
                language: loop_ctx.file.language,
            };
            let has_layout_partials = matches!(
                spec.layout,
                BindingLayout::Selected(layout_idx)
                    if loop_ctx
                        .populated
                        .partials
                        .get(&GroupLayoutKey {
                            group: key,
                            layout: layout_idx,
                        })
                        .is_some_and(|list| !list.is_empty())
            );
            let has_named_partials = loop_ctx
                .group_named
                .get(&key)
                .is_some_and(|res| !res.partials.is_empty());
            if has_layout_partials || has_named_partials || verdict == Verdict::DeferredEmpty {
                continue;
            }
            let (Some(group), Some(worker_group)) =
                (shared.groups.0.get(&key), core.groups.get_mut(&key))
            else {
                continue;
            };
            let plan = BoundPlanView::from(&group.bound).0;
            if worker_group.buffers.prefix().has_matchers(plan) == Presence::Absent {
                continue;
            }
            let Some(&binding_num) = group.place_to_binding.get(&enabled.binding) else {
                continue;
            };
            let Ok(cut) = BoundCutView::from((&group.bound, binding_num)).0 else {
                continue;
            };
            match cut {
                RuleCut::FileLocal => {
                    if verdict == Verdict::ExactCandidate
                        && spec.layout == BindingLayout::NoneNeeded
                    {
                        continue;
                    }
                    if let Ok(emit) = BoundEmitView::from((&group.bound, binding_num)).0 {
                        worker_group.buffers.selection()(|_| NativeExtent::Own)
                            .activate_root(plan, emit.node);
                    }
                }
                RuleCut::Split(cut) => {
                    for crossing in &cut.crossing {
                        if let Ok(root) =
                            BoundNodeView::from((&group.bound, binding_num, crossing.step)).0
                        {
                            worker_group.buffers.selection()(|_| NativeExtent::Own)
                                .activate_root(plan, root);
                        }
                    }
                }
                RuleCut::ProjectOnly => {}
            }
        }
        this
    }

    /// Configures the active frame slot coloring on every prepared group matching `language`.
    fn apply_group_coloring(self, language: FileLanguage, canonical_order: BindingOrder) -> Self {
        let this = self;
        if let Some(core) = this.scratch.core.as_mut() {
            for (key, worker_group) in &mut core.groups {
                if key.language != language {
                    continue;
                }
                let coloring = if canonical_order == BindingOrder::Canonical
                    && let Some(group) = core.shared.groups.0.get(key)
                {
                    group.release_schedule.coloring.clone()
                } else {
                    FrameColoring::Identity
                };
                worker_group.buffers.set_coloring(coloring);
            }
        }
        this
    }
}
