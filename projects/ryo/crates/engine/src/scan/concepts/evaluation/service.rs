// ignore: idiomatic.arch/file-length - Cohesive per-file evaluation service combining EvaluationService, project layout population, named relation reads, carry/frontier flushing, and scoped lazy-fill refusal propagation.

//! Constructed [`EvaluationService`] driving per-file screening, project layout population,
//! rule dispatch, carry/frontier flushing, and scoped lazy-fill refusal propagation.
use super::interface::{EvaluationServicePort, EvaluationSessionServicePort};
use super::types::{BindingOrder, EvalFileView, EvalPhaseState, EvalSessionState, LoadSharing};
use crate::answers::types::{AbsentWord, AnswerPlace};
use crate::file_visit::types::{FileDemand, FrozenScan, GroupKey, ReleaseTurn, ScanScratch};
use crate::project_tables::interface::{FileTablesServicePort as _, ProjectTablesServicePort};
use crate::project_tables::types::FileTablesRequest;
use crate::scan::concepts::catalog_snapshot::types::{CapturedExtent, CapturedName, CatalogView};
use crate::scan::concepts::crossing_origins::interface::{
    CrossingOriginsServicePort, CrossingTablesServicePort as _,
};
use crate::scan::concepts::crossing_origins::types::BatchPopulation;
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
use crate::scan::concepts::outcomes::types::{FrontierScope, QueuedFrontierKind};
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
use crate::scan::concepts::screening_pass::types::{FileLend, LentWalk};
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
use core::ops::ControlFlow;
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

/// Retained screening, rule-dispatch, upfront-fill, and instrumentation policies.
pub(super) struct EvalPolicies<Pass, Dispatch, U, I> {
    /// Two-pass per-file screening collaborator.
    pass: Pass,
    /// Per-rule dispatch child service.
    dispatch: Dispatch,
    /// Resolve and propagate file relations.
    upfront: U,
    /// Measuring adapter.
    instruments: I,
}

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
        let Some(group) = shared.groups.get(&key) else {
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
        let Some(group) = shared.groups.get(&key) else {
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
pub(super) struct EvaluationService<P, State = ()> {
    /// Selected screening, rule-dispatch, upfront-fill, and instrumentation policies.
    policies: P,
    /// Idle `()` on root service, or borrowed file session / evaluation phase state.
    state: State,
}

impl<P, State> Debug for EvaluationService<P, State> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(EvaluationService))
            .finish_non_exhaustive()
    }
}

impl<P> AsRef<P> for EvaluationService<P> {
    fn as_ref(&self) -> &P {
        &self.policies
    }
}

#[cfg(test)]
impl<P> EvaluationService<P> {
    pub(super) fn check_scoped_lazy_failures<A>(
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
}

impl<Pass, Dispatch, U, I> EvaluationService<EvalPolicies<Pass, Dispatch, U, I>>
where
    I: Instruments,
    U: UpfrontFillServicePort,
{
    /// Constructs an [`EvaluationService`] owning the injected pass, dispatch, upfront fill, and instruments.
    #[must_use = "Store EvaluationService inside FileLendService."]
    pub(super) fn new(pass: Pass, dispatch: Dispatch, upfront: U, instruments: I) -> Self {
        Self {
            policies: EvalPolicies {
                pass,
                dispatch,
                upfront,
                instruments,
            },
            state: (),
        }
    }
}

impl<S, I, Pass, Dispatch, U> EvaluationServicePort<S, I>
    for EvaluationService<EvalPolicies<Pass, Dispatch, U, I>>
where
    S: Tables,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Dispatch: RuleDispatchServicePort<S> + Send + Sync,
    U: UpfrontFillServicePort + Send + Sync,
{
    fn instruments(&self) -> &I {
        &self.policies.instruments
    }

    type Session<'a, 's, 'f, L, X, Exec, P, O, F>
        = EvaluationService<
        &'a EvalPolicies<Pass, Dispatch, U, I>,
        EvalSessionState<'a, 's, 'f, S, L, I, X, Exec, P, O, F>,
    >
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

impl<'a, 's, 'f, Owner, Pol, S, L, I, X, Exec, P, O, F>
    From<(
        &'a Owner,
        &'a mut ScanScratch<'s, S, L, (), I, Exec>,
        &'a mut X,
        &'a [P],
        &'a O,
        LentFileLoan<'f, F>,
    )> for EvaluationService<&'a Pol, EvalSessionState<'a, 's, 'f, S, L, I, X, Exec, P, O, F>>
where
    Owner: AsRef<Pol>,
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
        Self {
            policies: owner.as_ref(),
            state: EvalSessionState {
                scratch,
                sink,
                projects,
                file_project,
                lent,
            },
        }
    }
}

/// Extracted source bytes and initial lend counters for a visited file.
struct InitialFileBytes<'a> {
    /// Raw bytes for the visited file (empty when unreadable or missing).
    source_bytes: FileBytes<'a>,
    /// Seeded scan counters reflecting whether a language model was lent.
    counters: ScanCounters,
}

/// Maps a lent language file into screening's [`FileLend`] representation without releasing the borrow.
fn lent_file_to_screen<'l, 'f, F>(lent: &'l mut LentFileLoan<'f, F>) -> FileLend<'l, 'f, F> {
    match lent {
        LentFileLoan::Lent(lf) => FileLend::Lent(LentWalk {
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
        LentFileLoan::Absent => FileLend::NotLent,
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

/// Extracts source bytes and initial counters with `files_lent` seeded from `lent`.
fn file_bytes_and_counters<'a, F>(
    file: &'a ScanFile<'a>,
    lent: &LentFileLoan<'_, F>,
) -> InitialFileBytes<'a> {
    let source_bytes = match file.read {
        FileRead::Available { bytes, .. } => bytes,
        FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
    };
    let counters = ScanCounters {
        files_lent: Count::from(usize::from(matches!(lent, LentFileLoan::Lent(_)))),
        ..ScanCounters::default()
    };
    InitialFileBytes {
        source_bytes,
        counters,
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

/// Captured pre-turn certified count and release location across one rule dispatch.
#[derive(Clone, Copy)]
struct TurnStartInfo {
    /// Certified rule counter snapshot before dispatching this rule.
    prev_certified: RuleCount,
    /// Target group/binding metadata for pre- and post-turn frame release.
    loc: TurnReleaseLoc,
}

impl<'a, S, I, Pass, Dispatch, U, L, X, Exec, P, O, F, A> EvaluationSessionServicePort<A>
    for EvaluationService<
        &'a EvalPolicies<Pass, Dispatch, U, I>,
        EvalSessionState<'a, '_, '_, S, L, I, X, Exec, P, O, F>,
    >
where
    S: Tables<Answers = A>,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Dispatch: RuleDispatchServicePort<S>,
    U: UpfrontFillServicePort,
    L: Locate,
    X: CrossFileSinkServicePort<S, I>,
    Exec: RunServicePort<S>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    F: FactAccess,
{
    fn evaluate_file_body(
        mut self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<A>,
    ) -> ScanResult {
        let InitialFileBytes {
            source_bytes,
            counters,
        } = file_bytes_and_counters(file, &self.state.lent);
        self = self.record_project_notes_and_manifest(file, source_bytes);
        let screened = ScreenedFileServicePort::pass(Pass::File::from((
            &self.policies.pass,
            file,
            self.state.projects,
            lent_file_to_screen(&mut self.state.lent),
            &mut *self.state.scratch,
        )));
        let verdicts: Vec<Verdict> = screened.as_ref().iter().map(|rule| rule.verdict).collect();
        let view = EvalFileView {
            file,
            demand,
            source_bytes,
            verdicts: &verdicts,
        };
        self.run_evaluation_turns(&view, counters, findings)
    }
}

impl<'a, S, I, Pass, Dispatch, U, L, X, Exec, P, O, F>
    EvaluationService<
        &'a EvalPolicies<Pass, Dispatch, U, I>,
        EvalSessionState<'a, '_, '_, S, L, I, X, Exec, P, O, F>,
    >
where
    S: Tables,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Dispatch: RuleDispatchServicePort<S>,
    U: UpfrontFillServicePort,
    L: Locate,
    X: CrossFileSinkServicePort<S, I>,
    Exec: RunServicePort<S>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    F: FactAccess,
{
    /// Records file notes and manifest text into `self.state.sink` when requested for cross-file state.
    fn record_project_notes_and_manifest(
        self,
        file: &ScanFile<'_>,
        source_bytes: FileBytes<'_>,
    ) -> Self {
        let this = self;
        if let ProjectNotes::Wanted { manifest } = file.project {
            if let FileLanguage::Claimed(lang_num) = file.language {
                let notes = match &this.state.lent {
                    LentFileLoan::Lent(lent_file) => lent_file.notes.clone(),
                    LentFileLoan::Absent => Bytes::default(),
                };
                CrossFileSinkServicePort::notes(this.state.sink, file.file, lang_num, notes);
            }
            let raw_bytes: &[u8] = source_bytes.into();
            if manifest == ManifestRole::Manifest
                && matches!(file.read, FileRead::Available { .. })
                && let Ok(text) = core::str::from_utf8(raw_bytes)
            {
                CrossFileSinkServicePort::manifest(
                    this.state.sink,
                    file.file,
                    ManifestText::from(text.to_owned()),
                );
            }
        }
        this
    }

    /// Opens phase bookkeeping and executes each enabled rule turn on the prepared file.
    fn run_evaluation_turns<A>(
        self,
        view: &EvalFileView<'_>,
        mut counters: ScanCounters,
        findings: &'a mut FileAnswers<A>,
    ) -> ScanResult
    where
        S: Tables<Answers = A>,
    {
        let policies = self.policies;
        let EvalSessionState {
            scratch,
            sink,
            projects,
            file_project,
            lent,
        } = self.state;
        let Some(core) = scratch.core.as_mut() else {
            return ScanResult {
                counters,
                status: Ok(()),
            };
        };
        counters.distinct_pairs = core.last_distinct_pairs;
        counters.literal_positions = core.last_literal_positions;
        let first_finding_idx = Count::from(findings.rules.len());
        let phase = EvaluationService {
            policies,
            state: EvalPhaseState {
                core,
                sink,
                projects,
                file_project,
                lent,
                findings,
                counters,
                group_batches: BTreeMap::new(),
                next_block: CarriedBlock::from(0_u32),
                queued_frontiers: Vec::new(),
                certified_rules: FxHashSet::default(),
                syntax_rejected: Presence::Absent,
                language_name: LanguageName::from(String::new()),
                initial_refusals: FxHashMap::default(),
                populated: empty_populated_layouts(),
                group_named: BTreeMap::new(),
                first_finding_idx,
                load_sharing: LoadSharing::Single,
                canonical_order: BindingOrder::NonCanonical,
            },
        };
        let mut eval_start = Some(policies.instruments.enter(ScanPoint::ScanEvaluation.into()));
        let mut phase = match phase.start_phase(view, &mut eval_start) {
            ControlFlow::Break(done) => return done,
            ControlFlow::Continue(ready) => ready,
        };
        let mut next_unreleased: Vec<GroupTurnCursor> = Vec::new();
        for (rule_idx, enabled) in view.file.rules.rules.iter().enumerate() {
            let idx = Count::from(rule_idx);
            let EvalStep {
                next: ready_phase,
                value: started,
            } = phase.begin_rule_turn(view, idx, enabled, &mut next_unreleased);
            phase = ready_phase;
            let loop_ctx = RuleLoopContext {
                file: view.file,
                source_bytes: view.source_bytes,
                syntax_rejected: phase.state.syntax_rejected,
                language_name: &phase.state.language_name,
                initial_refusals: &phase.state.initial_refusals,
                verdicts: view.verdicts,
                populated: &phase.state.populated,
                group_named: &phase.state.group_named,
            };
            let turn_core = &mut *phase.state.core;
            let mut locate = |span: ByteSpan, source: FileBytes<'_>| {
                valid_place_bytes(span, source).map_or_else(zero_answer_place, |bytes| {
                    place_to_answer(turn_core.locator.locator.place_of(bytes, span.start))
                })
            };
            let mut state = RuleDispatchState {
                shared: turn_core.shared,
                groups: &mut turn_core.groups,
                empty_tree: &turn_core.empty_tree,
                reader_store: &turn_core.reader_store,
                group_host_tables: &turn_core.group_host_tables,
                empty_hosts: &turn_core.empty_hosts,
                group_batches: &mut phase.state.group_batches,
                next_block: &mut phase.state.next_block,
                queued_frontiers: &mut phase.state.queued_frontiers,
                findings: phase.state.findings,
                counters: &mut phase.state.counters,
            };
            RuleTurnServicePort::evaluate_enabled_rule(
                Dispatch::Turn::from((
                    &policies.dispatch,
                    &loop_ctx,
                    &mut phase.state.lent,
                    &mut state,
                    &mut locate,
                )),
                idx,
                enabled,
            );
            phase = phase.complete_rule_turn(started, idx, &mut next_unreleased);
        }
        phase.finish_evaluation_phase(view, eval_start)
    }
}

impl<'a, S, I, Pass, Dispatch, U, L, X, Exec, P, O, F, A>
    EvaluationService<
        &'a EvalPolicies<Pass, Dispatch, U, I>,
        EvalPhaseState<'a, '_, '_, S, L, X, Exec, P, O, F, A>,
    >
where
    S: Tables<Answers = A>,
    I: Instruments,
    Pass: ScreeningPassServicePort<I>,
    Dispatch: RuleDispatchServicePort<S>,
    U: UpfrontFillServicePort,
    L: Locate,
    X: CrossFileSinkServicePort<S, I>,
    Exec: RunServicePort<S>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    F: FactAccess,
{
    /// Resolves the producing language name for `language` from the frozen scan state.
    fn resolve_active_language_name(&self, language: FileLanguage) -> LanguageName {
        match language {
            FileLanguage::Claimed(lang_num) => self
                .state
                .core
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

    /// Returns the group key to sync before evaluating `enabled` when load sharing is active.
    fn sync_group_key_for(
        &self,
        file_language: FileLanguage,
        enabled: &EnabledRule,
    ) -> Option<GroupKey> {
        if self.state.load_sharing != LoadSharing::Multiple {
            return None;
        }
        let spec = self
            .state
            .core
            .shared
            .bindings
            .get(usize::from(enabled.binding.0))?;
        Some(GroupKey {
            load: spec.load,
            language: file_language,
        })
    }

    /// Releases expired frame slots for `loc.binding` at `phase` when canonical and not skipped.
    fn release_binding_turn(
        self,
        loc: TurnReleaseLoc,
        phase: ReleasePhase,
        next_unreleased: &mut Vec<GroupTurnCursor>,
    ) -> Self {
        let this = self;
        let core = &mut *this.state.core;
        let shared = core.shared;
        if this.state.canonical_order != BindingOrder::Canonical
            || loc.screening == TurnScreening::Skipped
        {
            return this;
        }
        let Some(spec) = shared.bindings.get(usize::from(loc.binding.0)) else {
            return this;
        };
        let key = GroupKey {
            load: spec.load,
            language: loc.language,
        };
        let (Some(group), Some(worker_group)) =
            (shared.groups.get(&key), core.groups.get_mut(&key))
        else {
            return this;
        };
        let Some(&binding_num) = group.place_to_binding.get(&loc.binding) else {
            return this;
        };
        let ordinal = usize::from(binding_num.0);
        let target = match phase {
            ReleasePhase::BeforeBinding => {
                let Some(prev) = ordinal.checked_sub(1_usize) else {
                    return this;
                };
                prev
            }
            ReleasePhase::AfterBinding => ordinal,
        };
        let schedule = &group.release_schedule;
        if schedule.offsets.is_empty() {
            return this;
        }
        let turn = ReleaseTurn(target);
        let start_turn = if let Some(entry) = next_unreleased
            .iter_mut()
            .find(|cursor| cursor.group == key)
        {
            let prev = entry.turn.0;
            if turn.0 < prev {
                return this;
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
        this
    }

    /// Syncs shared fact caches if needed, releases pre-turn frame slots, and snapshots `certified`.
    fn begin_rule_turn(
        self,
        view: &EvalFileView<'_>,
        idx: Count,
        enabled: &EnabledRule,
        next_unreleased: &mut Vec<GroupTurnCursor>,
    ) -> EvalStep<Self, TurnStartInfo> {
        if let Some(key) = self.sync_group_key_for(view.file.language, enabled) {
            let sync_core = &mut *self.state.core;
            GroupSyncServicePort::sync_group_fact_cache(
                U::Sync::from((
                    &self.policies.upfront,
                    sync_core.shared,
                    &sync_core.reader_store,
                    &mut sync_core.groups,
                )),
                key,
            );
        }
        let loc = turn_release_loc(
            view.file.language,
            enabled.binding,
            self.policies.dispatch.verdict(view.verdicts, idx),
        );
        let this = self.release_binding_turn(loc, ReleasePhase::BeforeBinding, next_unreleased);
        let prev_certified = this.state.counters.certified;
        EvalStep {
            next: this,
            value: TurnStartInfo {
                prev_certified,
                loc,
            },
        }
    }

    /// Records certification when counters advance and releases expired frame slots after a rule turn.
    fn complete_rule_turn(
        self,
        started: TurnStartInfo,
        idx: Count,
        next_unreleased: &mut Vec<GroupTurnCursor>,
    ) -> Self {
        let mut this = self;
        if this.state.counters.certified != started.prev_certified {
            let _inserted = this.state.certified_rules.insert(idx);
        }
        this.release_binding_turn(started.loc, ReleasePhase::AfterBinding, next_unreleased)
    }

    /// Prepares layouts, named tables, and prefix passes, leaving `eval_start` if aborted early.
    fn start_phase(
        self,
        view: &EvalFileView<'_>,
        eval_start: &mut Option<I::Start>,
    ) -> ControlFlow<ScanResult, Self> {
        let instruments = &self.policies.instruments;
        match self.begin_evaluation_phase(view) {
            ControlFlow::Break(done) => {
                if let Some(token) = eval_start.take() {
                    instruments.leave(token, &[]);
                }
                ControlFlow::Break(done)
            }
            ControlFlow::Continue(ready) => ControlFlow::Continue(ready),
        }
    }

    /// Prepares project layouts, named relations, group coloring, and prefix passes before rules run.
    fn begin_evaluation_phase(self, view: &EvalFileView<'_>) -> ControlFlow<ScanResult, Self> {
        let mut this = self;
        let syntax_rejected = if matches!(
            &this.state.lent,
            LentFileLoan::Lent(lf) if lf.completeness.syntax == SyntaxCompleteness::Incomplete
        ) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let language_name = this.resolve_active_language_name(view.file.language);
        let initial_refusals: FxHashMap<Count, FileRefusal> = view
            .demand
            .initial_refusals
            .iter()
            .map(|item| (item.rule_index, item.refusal.clone()))
            .collect();
        let proj_start = this
            .policies
            .instruments
            .enter(ScanPoint::ScanProjectTables.into());
        let populated =
            match this.populate_project_layouts(view.file, view.verdicts, &initial_refusals) {
                EvalResult::Ok { next, value } => {
                    this = next;
                    value
                }
                EvalResult::Err {
                    next: err_next,
                    error,
                } => {
                    err_next.policies.instruments.leave(proj_start, &[]);
                    let cleaned = err_next.reset_group_file_state().next;
                    return ControlFlow::Break(ScanResult {
                        counters: cleaned.state.counters,
                        status: Err(ScanError::ProjectTables(error)),
                    });
                }
            };
        this.state.counters.visit_projects = populated.visit_projects;
        this.policies.instruments.leave(proj_start, &[]);
        this = this.advance_next_file_locator();
        let EvalStep {
            next: after_named,
            value: group_named,
        } = this.measure_read_group_named_tables(view, &language_name);
        this = after_named;
        let load_sharing = if this
            .state
            .core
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
        let canonical_order = is_canonical_binding_order(
            view.file.rules.rules,
            view.file.language,
            this.state.core.shared,
        );
        let loop_ctx = RuleLoopContext {
            file: view.file,
            source_bytes: view.source_bytes,
            syntax_rejected,
            language_name: &language_name,
            initial_refusals: &initial_refusals,
            verdicts: view.verdicts,
            populated: &populated,
            group_named: &group_named,
        };
        this = this
            .apply_group_coloring(view.file.language, canonical_order)
            .run_group_prefix_passes(&loop_ctx);
        this.state.syntax_rejected = syntax_rejected;
        this.state.language_name = language_name;
        this.state.initial_refusals = initial_refusals;
        this.state.populated = populated;
        this.state.group_named = group_named;
        this.state.load_sharing = load_sharing;
        this.state.canonical_order = canonical_order;
        ControlFlow::Continue(this)
    }

    /// Flushes carried frontiers, releases tables, resets caches, and applies scoped lazy failures.
    fn finish_evaluation_phase(
        self,
        view: &EvalFileView<'_>,
        eval_start: Option<I::Start>,
    ) -> ScanResult {
        let mut this = self;
        let populated_tables = core::mem::take(&mut this.state.populated.tables);
        let group_named = core::mem::take(&mut this.state.group_named);
        let first_finding_idx = this.state.first_finding_idx;
        this = this
            .flush_carried_frontiers(view.file.file, view.file.language)
            .release_carried_tables()
            .release_populated_tables(populated_tables)
            .release_named_tables(group_named);
        let EvalStep {
            next: after_reset,
            value: failed_by_group,
        } = this.reset_group_file_state();
        this = after_reset;
        apply_scoped_lazy_failures(
            &failed_by_group,
            view.file.language,
            view.file.rules.rules,
            &this.state.certified_rules,
            this.state.core.shared,
            this.state.findings,
            first_finding_idx,
        );
        let counters = this.state.counters;
        if let Some(token) = eval_start {
            this.policies.instruments.leave(token, &[]);
        }
        ScanResult {
            counters,
            status: Ok(()),
        }
    }

    /// Advances the per-worker file locator under the `ScanNextFile` measurement window.
    fn advance_next_file_locator(self) -> Self {
        let next_start = self
            .policies
            .instruments
            .enter(ScanPoint::ScanNextFile.into());
        self.state.core.locator.locator.next_file();
        self.policies.instruments.leave(next_start, &[]);
        self
    }

    /// Reads surviving group named tables under the `ScanNamed` measurement window.
    fn measure_read_group_named_tables(
        self,
        view: &EvalFileView<'_>,
        language_name: &LanguageName,
    ) -> EvalStep<Self, BTreeMap<GroupKey, NamedReadResult<S::Table>>> {
        let named_start = self.policies.instruments.enter(ScanPoint::ScanNamed.into());
        let step =
            self.read_group_named_tables(view.file, view.demand, view.source_bytes, language_name);
        step.next.policies.instruments.leave(named_start, &[]);
        step
    }

    /// Releases already-populated project tables back to their owning group buffers.
    fn release_populated_tables(
        self,
        tables: BTreeMap<GroupLayoutKey, Vec<NamedEntry<S::Table>>>,
    ) -> Self {
        let this = self;
        for (table_key, rel_entries) in tables {
            if let Some(worker_group) = this.state.core.groups.get_mut(&table_key.group) {
                for entry in rel_entries {
                    worker_group.buffers.writes().release(entry.value);
                }
            }
        }
        this
    }

    /// Releases every newly materialized (`Owned`) carried table in `group_batches` back to its
    /// owning group buffers after `flush_carried_frontiers` has streamed all blocks.
    fn release_carried_tables(self) -> Self {
        let mut this = self;
        let batches = core::mem::take(&mut this.state.group_batches);
        let origins = this.policies.dispatch.origins();
        for (key, batch) in batches {
            if let Some(worker_group) = this.state.core.groups.get_mut(&key) {
                let mut writes = worker_group.buffers.writes();
                <Dispatch::Origins as CrossingOriginsServicePort>::Tables::from((
                    origins,
                    &this.state.core.reader_store,
                    &mut writes,
                ))
                .release_owned(batch);
            }
        }
        this
    }

    /// Releases named relation tables back to their owning group buffers.
    fn release_named_tables(
        self,
        group_named: BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    ) -> Self {
        let this = self;
        for (key, named_res) in group_named {
            if let Some(worker_group) = this.state.core.groups.get_mut(&key) {
                for entry in named_res.tables {
                    worker_group.buffers.writes().release(entry.value);
                }
            }
        }
        this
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
            let Some(spec) = this
                .state
                .core
                .shared
                .bindings
                .get(usize::from(enabled.binding.0))
            else {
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
                || usize::from(layout_idx) >= this.state.projects.len()
                || !this.state.core.groups.contains_key(&key)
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
        let Some(project_tables) = this.state.projects.get(usize::from(layout_idx)) else {
            return EvalResult::Ok {
                next: this,
                value: LayoutFill {
                    tables: Vec::new(),
                    partial: Vec::new(),
                    visit_projects: Count::from(0_usize),
                },
            };
        };
        let catalog = &this.state.core.shared.catalog;
        let Some(worker_group) = this.state.core.groups.get_mut(&table_key.group) else {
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
            let Some(shape) = CatalogView::from((catalog, rel)).shape else {
                continue;
            };
            let prepared = worker_group.buffers.writes().prepare(shape);
            fillers.push(worker_group.buffers.writes().write_filled(&prepared));
        }
        let default_notes = Bytes::default();
        let notes = match &this.state.lent {
            LentFileLoan::Lent(lent_file) => lent_file.notes,
            LentFileLoan::Absent => &default_notes,
        };
        let read_res =
            match P::File::from((project_tables, (this.state.file_project, &mut *fillers)))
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
                    let table = worker_group.buffers.as_ref().bound(&validated);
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

    /// Streams staged carried blocks via `CrossFileSinkServicePort::carry`, isolating group carry errors.
    fn flush_carried_frontiers(self, file_id: FileId, language: FileLanguage) -> Self {
        let this = self;
        let origins = this.policies.dispatch.origins();
        let mut carry_refusals: FxHashMap<GroupKey, FileRefusal> = FxHashMap::default();
        for (key, batch) in &this.state.group_batches {
            if origins.population(batch) == BatchPopulation::Empty {
                continue;
            }
            if let (Some(group), Some(worker_group)) = (
                this.state.core.shared.groups.get(key),
                this.state.core.groups.get_mut(key),
            ) {
                let tables = batch.staged.iter().map(|entry| CarryTable {
                    block: entry.block,
                    table: &entry.table,
                    retained: &entry.retained,
                });
                let source = CarrySource {
                    paths: this.state.core.shared.paths,
                    symbols: &worker_group.dictionary,
                    reserved: &group.reserved_ids,
                    absent: group.absent,
                    language,
                };
                if let Err(table_err) =
                    X::Writer::from((&mut *this.state.sink, worker_group.buffers.writes()))
                        .carry(source, file_id, tables)
                {
                    let _old = carry_refusals.insert(*key, FileRefusal::Table(table_err));
                }
            }
        }
        for queued in &this.state.queued_frontiers {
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
            this.state
                .sink
                .frontier(file_id, queued.binding, queued.request, part);
        }
        this
    }

    /// Reads surviving language-declared named tables for active groups matching `file.language`.
    fn read_group_named_tables(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        source_bytes: FileBytes<'_>,
        language_name: &LanguageName,
    ) -> EvalStep<Self, BTreeMap<GroupKey, NamedReadResult<S::Table>>> {
        let mut this = self;
        let mut group_named: BTreeMap<GroupKey, NamedReadResult<S::Table>> = BTreeMap::new();
        if demand.named.is_empty() && demand.absent_named.is_empty() {
            return EvalStep {
                next: this,
                value: group_named,
            };
        }
        let matching_keys: Vec<GroupKey> = this
            .state
            .core
            .groups
            .keys()
            .copied()
            .filter(|key| key.language == file.language)
            .collect();
        if !demand.named.is_empty()
            && let LentFileLoan::Lent(lent_file) = &mut this.state.lent
            && let Some(&first_key) = matching_keys.first()
            && let Some(first_group) = this.state.core.groups.get_mut(&first_key)
        {
            let raw_bytes: &[u8] = source_bytes.into();
            let named_ctx = NamedReadContext {
                language: language_name,
                schemas: &demand.named,
                bounds: ExtentBounds {
                    home: file.file,
                    elements: Count::from(usize::from(FileSummary::from(lent_file.tree).elements)),
                    bytes: Count::from(raw_bytes.len()),
                },
            };
            let mut buffers = NamedReadBuffers {
                named_words: lent_file.named_words,
                run_words: &mut first_group.dictionary,
                reserved: &first_group.reserved,
                named_cache: &mut first_group.named_word_cache,
            };
            let first_res = <<U::Words as FileInputsServicePort>::Relations as FileRelationsServicePort>::Named::from((
                this.policies.upfront.words().relations(),
                &mut first_group.buffers.writes(),
                &mut *lent_file.facts,
            ))
            .read_named_tables(&named_ctx, &mut buffers);
            let _old = group_named.insert(first_key, first_res);
            if let Some(peer_keys) = matching_keys.get(1_usize..)
                && !peer_keys.is_empty()
            {
                this = this.copy_named_results_to_peers(
                    first_key,
                    peer_keys,
                    &demand.named,
                    &mut group_named,
                );
            }
        }
        if !demand.absent_named.is_empty() {
            for &key in &matching_keys {
                if let Some(group) = this.state.core.groups.get_mut(&key) {
                    let entry = group_named.entry(key).or_default();
                    for schema in &demand.absent_named {
                        let shape = this
                            .policies
                            .upfront
                            .words()
                            .relations()
                            .named_shape(schema);
                        let prepared = group.buffers.writes().prepare(&shape);
                        let empty = group
                            .buffers
                            .writes()
                            .write(&prepared, RowCount::from(0_usize))
                            .finish();
                        entry.tables.push(NamedEntry {
                            relation: RelationName::from(<&str>::from(schema.name).to_owned()),
                            value: empty,
                        });
                    }
                }
            }
        }
        EvalStep {
            next: this,
            value: group_named,
        }
    }

    /// Copies read named tables, errors, and partials from `first_key` into peer groups sharing the same language.
    fn copy_named_results_to_peers(
        self,
        first_key: GroupKey,
        peer_keys: &[GroupKey],
        schemas: &[&FileRelation],
        group_named: &mut BTreeMap<GroupKey, NamedReadResult<S::Table>>,
    ) -> Self {
        let this = self;
        let core = &mut *this.state.core;
        let src_absent = core
            .shared
            .groups
            .get(&first_key)
            .map_or(AbsentWord::Missing, |group| group.absent);
        let shapes: FxHashMap<RelationName, Shape> = schemas
            .iter()
            .map(|schema| {
                (
                    RelationName::from(<&str>::from(schema.name).to_owned()),
                    this.policies
                        .upfront
                        .words()
                        .relations()
                        .named_shape(schema),
                )
            })
            .collect();
        for &peer_key in peer_keys {
            let Some(mut peer_group) = core.groups.remove(&peer_key) else {
                continue;
            };
            if let (Some(src_group), Some(src_res)) =
                (core.groups.get(&first_key), group_named.get(&first_key))
            {
                let dst_absent = core
                    .shared
                    .groups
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
                        let table = <<U::Words as FileInputsServicePort>::Relations as FileRelationsServicePort>::Copy::from((
                            this.policies.upfront.words().relations(),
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
        this
    }

    /// Releases per-file tables, resets caches and operator buffers, and records run counters.
    fn reset_group_file_state(self) -> EvalStep<Self, FxHashMap<GroupKey, Vec<Relation>>> {
        let mut this = self;
        let mut failed_by_group: FxHashMap<GroupKey, Vec<Relation>> = FxHashMap::default();
        let words = this.policies.upfront.words();
        let relations = words.relations();
        for (&key, worker_group) in &mut this.state.core.groups {
            if LazyFillState::from(&worker_group.fact_cache) == LazyFillState::Failed {
                let failed = FailedRelations::from(&worker_group.fact_cache).0;
                if !failed.is_empty() {
                    let _old = failed_by_group.insert(key, failed);
                }
            }
            this.policies
                .dispatch
                .record_run_counts(worker_group.buffers.counts(), &mut this.state.counters);
            <U::Words as FileInputsServicePort>::Reset::from((
                words,
                &mut worker_group.buffers.writes(),
            ))
            .release_all(&mut worker_group.fact_cache);
            let mut cleanup = <Pass::Screen as ScreenServicePort>::Cleanup::from((
                this.policies.pass.screen(),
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
        let core = &mut *this.state.core;
        core.position_words.clear();
        if core.position_words.capacity() > SOFT_CAP_POSITION_WORDS {
            core.position_words.shrink_to(SOFT_CAP_POSITION_WORDS);
        }
        if let Cow::Owned(field_words) = &mut core.file_field_words.0 {
            field_words.clear();
            if field_words.capacity() > SOFT_CAP_FILE_FIELD_WORDS {
                field_words.shrink_to(SOFT_CAP_FILE_FIELD_WORDS);
            }
        }
        EvalStep {
            next: this,
            value: failed_by_group,
        }
    }

    /// Executes the fused single-pass syntax prefix pass once per prepared group on whole-parse files.
    fn run_group_prefix_passes(self, loop_ctx: &RuleLoopContext<'_, S>) -> Self {
        let mut this = self;
        if loop_ctx.syntax_rejected == Presence::Present
            || !matches!(this.state.lent, LentFileLoan::Lent(_))
        {
            return this;
        }
        let mut any_matchers = Presence::Absent;
        let shared = this.state.core.shared;
        for (key, worker_group) in &mut this.state.core.groups {
            if key.language != loop_ctx.file.language {
                continue;
            }
            if let Some(group) = shared.groups.get(key)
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
        this = this.activate_surviving_prefix_roots(loop_ctx);
        let LentFileLoan::Lent(lent_file) = &this.state.lent else {
            return this;
        };
        let core = &mut *this.state.core;
        let frozen = core.shared;
        for (key, worker_group) in &mut core.groups {
            if key.language != loop_ctx.file.language {
                continue;
            }
            let Some(group) = frozen.groups.get(key) else {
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
                    &shared.catalog,
                    fact_cache,
                    rel,
                )
            });
            selection.execute_active_pass(
                plan,
                &PrefixPassInput {
                    tree: lent_file.tree,
                    source: OpenFileBytes::from(<&[u8]>::from(loop_ctx.source_bytes)),
                    kind_words: group.kind_words.as_ref(),
                    field_words: group.fixed_field_words.as_ref(),
                    text_kinds: &group.text_kinds,
                },
            );
        }
        this
    }

    /// Activates syntax prefix roots for every non-skipped, partial-free rule on the open file.
    fn activate_surviving_prefix_roots(self, loop_ctx: &RuleLoopContext<'_, S>) -> Self {
        let this = self;
        let core = &mut *this.state.core;
        let shared = core.shared;
        for (rule_idx, enabled) in loop_ctx.file.rules.rules.iter().enumerate() {
            if loop_ctx
                .initial_refusals
                .contains_key(&Count::from(rule_idx))
            {
                continue;
            }
            let verdict = this
                .policies
                .dispatch
                .verdict(loop_ctx.verdicts, Count::from(rule_idx));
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
                (shared.groups.get(&key), core.groups.get_mut(&key))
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
        let core = &mut *this.state.core;
        for (key, worker_group) in &mut core.groups {
            if key.language != language {
                continue;
            }
            let coloring = if canonical_order == BindingOrder::Canonical
                && let Some(group) = core.shared.groups.get(key)
            {
                group.release_schedule.coloring.clone()
            } else {
                FrameColoring::Identity
            };
            worker_group.buffers.set_coloring(coloring);
        }
        this
    }
}
