//! Replay corpus loads, cold compilation, and `.ryopack` restoration via `ryo_query::factory::new`.
use crate::fixtures;
use crate::load_queries;
use crate::outbound::corpus::memory as mem;
use crate::outbound::corpus::memory::CorpusFixture;
use crate::outbound::corpus::memory::SampleLanguage;
use crate::snapshots;
use instrumentation::{Instruments, Off};
use ryo_language::author::types::{Bytes, FilePath, GivenProjectInventory};
use ryo_operators::compare::types::Comparator;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::snapshot::schema::{MatcherPlanSnapshot, PrefixConditionSnapshot, SnapshotWord};
use ryo_operators::snapshot::types::{
    BoundOperationSnapshot, CandidatesSnapshot, MultiplicitySnapshot, OptionalAdmission,
    OptionalPreparedStep, ScalarSnapshot, SelectionSnapshot,
};
use ryo_plan::lower::errors::{PlanError, PlanLoweringError, WrittenText};
use ryo_plan::lower::schema::RuleId;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{
    LoadRequest, LoadedRules, ProgramBasesView, ProgramCutView, ProgramEmitView,
    ProgramSymbolsView, Programs,
};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::program_snapshot::types::{
    ProgramsRestoreFault, ProgramsSnapshot, ProgramsSnapshotFault,
};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, ExecutableMode, MemoryFile, PackCacheSelection, QueryBuildTag,
    QueryConfig, SchedulerSelection, SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError, Suite,
};
use ryo_symbols::lookup::types::{DictionaryView, TextBytes, TextId};
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::Write;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tempfile::TempDir;

/// The captured rules, independent of the input text passed to the real loader.
#[derive(Eq, PartialEq)]
pub(crate) struct LoadExpected {
    /// Descriptor order determines the original rule ordinals.
    queries: Vec<String>,
    /// Summary from the reference run.
    summary: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for LoadExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<Owner>::change(&mut self.summary)
    }
}

/// Recording wrapper around [`LoadServicePort`] verifying real compiled [`LoadedRules`] on the
/// single production invocation without ever calling the loader twice.
struct InspectingLoader<L> {
    /// Underlying real program loader.
    inner: L,
    /// Expected rule descriptors in sorted ordinal order.
    expected_queries: Vec<String>,
    /// Per-group verification summaries recorded from each single `load` invocation.
    captured: Arc<Mutex<Vec<Result<String, ReplayError>>>>,
}

impl<L: LoadServicePort> LoadServicePort for InspectingLoader<L> {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let loaded = self.inner.load(request);
        let verified = verify_loaded_group(&self.expected_queries, &loaded);
        self.captured
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(verified);
        loaded
    }
}

/// Inspect one compiled [`LoadedRules`] group and return its verified summary line.
fn verify_loaded_group(queries: &[String], group: &LoadedRules) -> Result<String, ReplayError> {
    let mut refused = group.refused.iter();
    let mut admitted = Vec::new();
    for (index, query) in queries.iter().enumerate() {
        let ordinal = RuleOrdinal::from(
            u32::try_from(index).map_err(|err| ReplayError::new(err.to_string()))?,
        );
        if query == "???" {
            if !refused.next().is_some_and(|error| {
                error.rule == ordinal
                    && matches!(
                        &error.refusal,
                        RuleRefusal::Plan(PlanError::Unplanned(PlanLoweringError::Unread(reason)))
                            if !reason.as_ref().is_empty()
                    )
            }) {
                return Err(ReplayError::new(format!(
                    "missing parse refusal for {ordinal:?}"
                )));
            }
            continue;
        }
        let (relation, subject, cut) = match query.as_str() {
            "filesystem.line-count" => ("filesystem.line-count", "lines", RuleCut::FileLocal),
            "cross_file" => ("filesystem.file", "path", RuleCut::ProjectOnly),
            other => return Err(ReplayError::new(format!("unknown load fixture {other}"))),
        };
        let emit = ProgramEmitView::from((&group.programs, ordinal))
            .0
            .map_err(|err| ReplayError::new(format!("missing emit for {ordinal:?}: {err:?}")))?;
        let inputs = ProgramBasesView::from((&group.programs, ordinal))
            .0
            .map_err(|err| ReplayError::new(format!("missing bases for {ordinal:?}: {err:?}")))?;
        let actual_cut = ProgramCutView::from((&group.programs, ordinal))
            .0
            .map_err(|err| ReplayError::new(format!("missing cut for {ordinal:?}: {err:?}")))?;
        if emit.subject.as_ref() != subject
            || !matches!(emit.key.as_slice(), [key] if key.as_ref() == subject)
            || !matches!(inputs, [base] if base.name.as_ref() == relation)
            || !matches!(
                (&cut, actual_cut),
                (RuleCut::FileLocal, RuleCut::FileLocal)
                    | (RuleCut::ProjectOnly, RuleCut::ProjectOnly)
            )
        {
            return Err(ReplayError::new(format!(
                "wrong program for {ordinal:?}: {emit:?}, {inputs:?}, {actual_cut:?}"
            )));
        }
        admitted.push(ordinal);
    }
    if refused.next().is_some() {
        return Err(ReplayError::new("unexpected additional refusal"));
    }
    match snapshots::program_snapshots(Off).snapshot_programs(&group.programs) {
        Ok(snapshot)
            if group.refused.is_empty()
                && snapshot
                    .admitted_index
                    .iter()
                    .map(|entry| entry.rule)
                    .eq(admitted.iter().copied())
                && snapshot
                    .emit_index
                    .iter()
                    .map(|entry| entry.rule)
                    .eq(admitted.iter().copied()) => {}
        Err(ProgramsSnapshotFault::HasRefusals) if !group.refused.is_empty() => {}
        _ => {
            return Err(ReplayError::new(
                "wrong admitted rules or refusal snapshot policy",
            ));
        }
    }
    Ok(format!(
        "query.load\tgroups=1\tadmitted={}\trefused={}",
        admitted.len(),
        group.refused.len()
    ))
}

/// Prepared state for [`LoadReplay`].
pub(crate) struct LoadState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Expected rule descriptors in sorted rule-id order.
    queries: Vec<String>,
    /// Component-selected kit observing `load.groups`.
    kit: ComponentKit,
}

/// Replay case for the `load/programs` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct LoadReplay;

impl ReplayCase<RecordingKit> for LoadReplay {
    const OPERATION: OperationId = OperationId::new("query.load");
    type Prepared = LoadState;
    type Expected = LoadExpected;
    type Output<'a>
        = Result<String, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = mem::load_corpus(capture)?;
        let expected = mem::expected_lines(capture, "query.load\t")?;
        let mut sorted_specs = fixture.rules.clone();
        sorted_specs.sort_by(|left, right| left.id.cmp(&right.id));
        let queries: Vec<String> = sorted_specs.iter().map(|spec| spec.query.clone()).collect();
        let expected = LoadExpected {
            queries: queries.clone(),
            summary: expected,
        };
        Ok(Preparation {
            prepared: LoadState {
                fixture,
                queries,
                kit: kit.at_point("load.groups"),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let loader = InspectingLoader {
            inner: fixtures::real_loader(),
            expected_queries: state.queries.clone(),
            captured: Arc::clone(&captured),
        };
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            pack_cache: PackCacheSelection::Disabled,
            corpus: CorpusSelection::Memory {
                files: Vec::new(),
                inventory: GivenProjectInventory::default(),
            },
            scheduler: SchedulerSelection::Sequential,
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (uc, _scans) = fixtures::build_replay_use_case(loader, config, None, state.kit.clone());
        let mut rules = BTreeMap::new();
        for spec in &state.fixture.rules {
            let id = RuleId::try_from(WrittenText::from(spec.id.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            let source = load_queries::real_ryoql_for_rule(&spec.query)
                .ok_or_else(|| ReplayError::new(format!("unknown fixture query {}", spec.query)))?;
            let _prev = rules.insert(id, mem::make_query_rule(source)?);
        }
        let has_broken = state.queries.iter().any(|query| query == "???");
        let request = mem::walked_request(PathBuf::from("load"), rules);
        match uc.query(request) {
            Ok(report) if !has_broken => {
                if !report.unread.is_empty() || !report.unknowns.is_empty() {
                    return Err(ReplayError::new(format!(
                        "unexpected load query partial report: {report:?}"
                    )));
                }
            }
            Err(QueryError::Unrunnable { .. }) if has_broken => {}
            other => {
                return Err(ReplayError::new(format!(
                    "unexpected query.load execution outcome (has_broken={has_broken}): {other:?}"
                )));
            }
        }
        let mut groups =
            std::mem::take(&mut *captured.lock().unwrap_or_else(PoisonError::into_inner));
        if groups.len() != 1_usize {
            return Err(ReplayError::new(format!(
                "expected one loaded group, got {}",
                groups.len()
            )));
        }
        groups.remove(0_usize)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(row) => mem::matches_rows(checks, "query.load summary", &expected.summary, &[row]),
            Err(err) => checks.check("query.load summary", Err(err)),
        }
    }
}

/// A cold load must compile once. A restored pack must bypass compilation.
#[derive(Clone, Copy)]
enum Start {
    /// No cache directory exists.
    Cold,
    /// A previous build left a valid pack.
    Warm,
}

/// Select the port envelope or a particular nested production call.
trait Target {
    /// Instrumentation supplied at adapter construction.
    type Kit: Instruments;
    /// Independently addressable operation.
    const OPERATION: OperationId;
    /// Initial on-disk state.
    const START: Start;
    /// Bind the shared recorder to this workload.
    fn kit(root: RecordingKit) -> Self::Kit;
}

/// Observe the complete cold load at `load.groups`.
struct LoadMiss;
impl Target for LoadMiss {
    type Kit = ComponentKit;
    const OPERATION: OperationId = OperationId::new("query.load.miss");
    const START: Start = Start::Cold;
    fn kit(root: RecordingKit) -> Self::Kit {
        root.at_point("load.groups")
    }
}

/// Observe the complete warm load at `load.groups`.
struct LoadHit;
impl Target for LoadHit {
    type Kit = ComponentKit;
    const OPERATION: OperationId = OperationId::new("query.load.hit");
    const START: Start = Start::Warm;
    fn kit(root: RecordingKit) -> Self::Kit {
        root.at_point("load.groups")
    }
}

/// An isolated dispatch in the selected load, indexed into the owner table below.
struct Selected<const INDEX: usize>;
impl<const INDEX: usize> Selected<INDEX> {
    /// Resolve the operation and point together at compile time.
    const OWNER: (&'static str, &'static str, Start) = match OWNERS.split_at(INDEX).1.first() {
        Some(owner) => *owner,
        None => ("", "", Start::Cold),
    };
}

impl<const INDEX: usize> Target for Selected<INDEX> {
    type Kit = ComponentKit;
    const OPERATION: OperationId = OperationId::new(Self::OWNER.0);
    const START: Start = Self::OWNER.2;
    fn kit(root: RecordingKit) -> Self::Kit {
        root.at_point(Self::OWNER.1)
    }
}

/// Standalone component name and exact production entry.
const OWNERS: &[(&str, &str, Start)] = &[
    (
        "query.pack.key",
        "ryo_query::domain::pack_cache::concepts::pack_key::service::compute_group_key",
        Start::Cold,
    ),
    (
        "query.pack.payload",
        "ryo_query::domain::pack_cache::concepts::program_codec::service::encode_programs_payload",
        Start::Cold,
    ),
    (
        "query.pack.plan",
        "ryo_query::domain::pack_cache::concepts::prepared_codec::service::enc_prepared",
        Start::Cold,
    ),
    (
        "query.pack.pool",
        "ryo_query::domain::pack_cache::concepts::pack_wire::service::writer_with_bytes",
        Start::Cold,
    ),
    (
        "query.pack.prefix",
        "ryo_query::domain::pack_cache::concepts::prefix_codec::service::enc_prefix",
        Start::Cold,
    ),
    (
        "query.pack.filter",
        "ryo_query::domain::pack_cache::concepts::prefix_pattern_codec::service::enc_node_filter",
        Start::Cold,
    ),
    (
        "query.pack.shapes",
        "ryo_query::domain::pack_cache::concepts::operator_codec::service::enc_shapes",
        Start::Cold,
    ),
    (
        "query.pack.selection",
        "ryo_query::domain::pack_cache::concepts::step_codec::service::enc_selection",
        Start::Cold,
    ),
    (
        "query.pack.prepared-calls",
        "ryo_query::domain::pack_cache::concepts::call_codec::service::enc_prepared_calls",
        Start::Cold,
    ),
    (
        "query.pack.prepared-select",
        "ryo_query::domain::pack_cache::concepts::call_args_codec::service::enc_prepared_select",
        Start::Cold,
    ),
    (
        "query.pack.catalog-calls",
        "ryo_query::domain::pack_cache::concepts::call_codec::service::enc_catalog_calls",
        Start::Cold,
    ),
    (
        "query.pack.catalog-select",
        "ryo_query::domain::pack_cache::concepts::call_args_codec::service::enc_catalog_select",
        Start::Cold,
    ),
    (
        "query.pack.frame-write",
        "ryo_query::domain::pack_cache::concepts::frame_codec::service::encode_pack",
        Start::Cold,
    ),
    (
        "query.pack.frame-read",
        "ryo_query::domain::pack_cache::concepts::frame_codec::service::decode_pack",
        Start::Warm,
    ),
];

/// Shared shape verification result populated by either cold compilation or warm pack restoration.
type ShapeCheck = Arc<Mutex<Option<Result<(), ReplayError>>>>;

/// Count real compilations independently of reported cache outcomes and verify cold shapes on the
/// single real invocation without calling the loader twice.
struct Counted<L> {
    /// Real parser, lowerer, and planner.
    loader: L,
    /// Calls observed by the verifier.
    calls: Arc<AtomicUsize>,
    /// Shape verification outcome recorded during cold compilation (if invoked).
    shapes_check: ShapeCheck,
}

impl<L: LoadServicePort> LoadServicePort for Counted<L> {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let _previous = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        let loaded = self.loader.load(request);
        let check = shapes(&loaded.programs, loaded.refused.is_empty());
        *self
            .shapes_check
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(check);
        loaded
    }
}

/// Recording wrapper around [`ProgramSnapshotServicePort`] verifying restored program shapes on
/// warm `.ryopack` cache hits.
#[derive(Clone)]
struct InspectingSnapshots<S> {
    /// Underlying real program snapshot service.
    inner: S,
    /// Shape verification outcome recorded during warm pack restoration (if invoked).
    shapes_check: ShapeCheck,
}

impl<S: ProgramSnapshotServicePort> ProgramSnapshotServicePort for InspectingSnapshots<S> {
    type Instruments = S::Instruments;

    fn snapshot_programs(
        &self,
        programs: &Programs,
    ) -> Result<ProgramsSnapshot, ProgramsSnapshotFault> {
        self.inner.snapshot_programs(programs)
    }

    fn restore_programs(
        &self,
        snapshot: ProgramsSnapshot,
    ) -> Result<Programs, ProgramsRestoreFault> {
        let restored = self.inner.restore_programs(snapshot)?;
        let check = shapes(&restored, true);
        *self
            .shapes_check
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(check);
        Ok(restored)
    }
}

/// Materialized request and cache location.
struct PackRequest<U> {
    /// Unified query use case selected before the clock starts.
    use_case: U,
    /// Temporary cache kept alive until verification completes.
    root: TempDir,
    /// Captured query text.
    source: String,
    /// Number of real compilations invoked.
    calls: Arc<AtomicUsize>,
    /// Shape verification outcome recorded on cold compile or warm restore.
    shapes_check: ShapeCheck,
}

/// Independent reference retained across the measured load.
#[derive(Eq, PartialEq)]
struct Expected {
    /// Pinned cache filename.
    filename: String,
    /// Complete frame from the reference build.
    frame: Vec<u8>,
}

impl<Owner: ?Sized> Counterexample<Owner> for Expected {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<Owner>::change(&mut self.frame)
    }
}

impl Expected {
    /// Verify the persisted effect even when a load returns the correct in-memory program.
    fn persisted<U>(&self, start: Start, request: &PackRequest<U>) -> Result<(), ReplayError> {
        let expected_calls = match start {
            Start::Cold => 1_usize,
            Start::Warm => 0_usize,
        };
        if request.calls.load(Ordering::Relaxed) != expected_calls {
            return Err(ReplayError::new(format!(
                "wrong number of real compiler calls: expected {expected_calls}, observed {}",
                request.calls.load(Ordering::Relaxed)
            )));
        }
        let mut entries = std::fs::read_dir(request.root.path().join("packs"))?;
        let file = entries
            .next()
            .transpose()?
            .ok_or_else(|| ReplayError::new("missing pack"))?;
        if entries.next().is_some()
            || file.file_name() != OsStr::new(&self.filename)
            || file.file_type()?.is_symlink()
            || std::fs::read(file.path())? != self.frame
        {
            return Err(ReplayError::new(
                "unexpected pack address, bytes or extra files",
            ));
        }
        Ok(())
    }
}

/// The historical dictionary assigns word 58 to the selected kind.
const ENTRY: u32 = 58;

/// Independent projection, access path, and predicate from `input.ryoql`.
fn expected_selection() -> BoundOperationSnapshot {
    let column = |ordinal: u32, kind| ScalarSnapshot::Column(0_usize.into(), ordinal.into(), kind);
    let word = u64::from(ENTRY).into();
    BoundOperationSnapshot::Select(SelectionSnapshot {
        select_admission: OptionalAdmission::Absent,
        select_candidates: CandidatesSnapshot::Literal {
            column: 1_u32.into(),
            key: word,
        },
        select_values: vec![
            column(0_u32, CellKind::Node),
            column(1_u32, CellKind::Symbol),
            column(2_u32, CellKind::Symbol),
            column(3_u32, CellKind::File),
            column(4_u32, CellKind::Span),
        ],
        select_condition: ScalarSnapshot::Compare(
            Comparator::Equal,
            Box::new(column(1_u32, CellKind::Symbol)),
            Box::new(ScalarSnapshot::Value(CellKind::Symbol, word)),
        ),
        select_multiplicity: MultiplicitySnapshot::All,
    })
}

/// Verifies the compiled or restored syntax selection shapes and plan nodes for `input.ryoql`.
fn shapes(programs: &Programs, no_refusals: bool) -> Result<(), ReplayError> {
    let snapshot = snapshots::program_snapshots(Off)
        .snapshot_programs(programs)
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let ordinal = RuleOrdinal::from(0_u32);
    if !no_refusals
        || !matches!(snapshot.admitted_index.as_slice(), [entry] if entry.rule == ordinal && usize::from(entry.index) == 0_usize)
        || !matches!(snapshot.emit_index.as_slice(), [entry] if entry.rule == ordinal && usize::from(entry.index) == 0_usize)
    {
        return Err(ReplayError::new("wrong pack admissions"));
    }
    let emit = ProgramEmitView::from((programs, ordinal))
        .0
        .map_err(|err| ReplayError::new(format!("missing pack emit: {err:?}")))?;
    let bases = ProgramBasesView::from((programs, ordinal))
        .0
        .map_err(|err| ReplayError::new(format!("missing pack bases: {err:?}")))?;
    if emit.subject.as_ref() != "file"
        || !matches!(emit.key.as_slice(), [key] if key.as_ref() == "span")
        || !matches!(bases, [base] if base.name.as_ref() == "syntax-tree")
    {
        return Err(ReplayError::new("wrong pack input, subject or key"));
    }
    let [plan] = snapshot.plans.as_slice() else {
        return Err(ReplayError::new("expected one prepared plan"));
    };
    let [base, select] = plan.nodes.as_slice() else {
        return Err(ReplayError::new("expected a base read and a selection"));
    };
    let matcher = MatcherPlanSnapshot::SingleNode {
        required_kinds: vec![SnapshotWord(u64::from(ENTRY))],
        condition: PrefixConditionSnapshot::Always,
        reads_base_text: Presence::Present,
        needs_text: Presence::Absent,
        needs_span: Presence::Absent,
    };
    let spelling: &[u8] = <&[u8]>::from(TextBytes::from((
        DictionaryView::from(ProgramSymbolsView::from(programs).0),
        TextId::from(ENTRY),
    )));
    if spelling != b"entry"
        || !matches!(
            plan.calls.as_slice(),
            [OperatorCall::Base(_), OperatorCall::Select(_)]
        )
        || !matches!(&base.step_binding, OptionalPreparedStep::Step(step) if step.payload == BoundOperationSnapshot::Read)
        || !matches!(&select.step_binding, OptionalPreparedStep::Step(step) if step.payload == expected_selection())
        || !matches!(plan.prefix.matchers.as_slice(), [actual] if actual.matcher_plan == matcher)
    {
        return Err(ReplayError::new("wrong bound syntax selection"));
    }
    Ok(())
}

/// Runs the persisted pack query through `QueryUseCase::query` against a non-empty corpus.
fn run_pack_query<U>(state: &PackRequest<U>) -> Result<(), ReplayError>
where
    U: QueryUseCase,
{
    let id = RuleId::try_from(WrittenText::from("rule_a".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(id, mem::make_query_rule(&state.source)?);
    let request = mem::walked_request(PathBuf::from("persisted"), rules);
    let report = state
        .use_case
        .query(request)
        .map_err(|err| ReplayError::new(err.to_string()))?;
    if report.rows.len() != 1_usize || !report.unread.is_empty() || !report.unknowns.is_empty() {
        return Err(ReplayError::new(format!(
            "unexpected pack query output (expected 1 row from non-empty corpus): {report:?}"
        )));
    }
    Ok(())
}

/// Reuse one historical pack across separately timed owners through `ryo_query::factory::new`.
struct PackReplay<T, U>(PhantomData<(T, U)>);

impl<T, U, F> ReplayCase<RecordingKit, F> for PackReplay<T, U>
where
    T: Target,
    F: FnOnce(PathBuf, Arc<AtomicUsize>, ShapeCheck) -> U,
    U: QueryUseCase + 'static,
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = PackRequest<U>;
    type Expected = Expected;
    type Output<'a> = (Result<(), ReplayError>, &'a PackRequest<U>);

    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let line = |name: &str| {
            std::str::from_utf8(capture.file(name)?)
                .map_err(|err| ReplayError::new(err.to_string()))
        };
        let source = line("input.ryoql")?.trim_end().to_owned();
        let key = line("key.txt")?.trim_end();
        if key.len() != 64_usize || !key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ReplayError::new("invalid pack key"));
        }
        let filename = format!("{key}.ryopack");
        let root = tempfile::tempdir()?;
        let frame = capture.file("frame.capture")?.to_vec();
        if matches!(T::START, Start::Warm) {
            let packs = root.path().join("packs");
            std::fs::create_dir_all(&packs)?;
            std::fs::write(packs.join(&filename), &frame)?;
        }
        let calls = Arc::new(AtomicUsize::new(0_usize));
        let shapes_check = Arc::new(Mutex::new(None));
        let use_case = kit(
            root.path().to_path_buf(),
            Arc::clone(&calls),
            Arc::clone(&shapes_check),
        );
        Ok(Preparation {
            prepared: PackRequest {
                use_case,
                root,
                source,
                calls,
                shapes_check,
            },
            expected: Expected { filename, frame },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (run_pack_query(state), state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "persisted frame and compiler calls",
            expected.persisted(T::START, actual.1),
        );
        let program_check = actual.0.and_then(|()| {
            actual
                .1
                .shapes_check
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .ok_or_else(|| ReplayError::new("pack run did not verify program shapes"))?
        });
        checks.check("prepared syntax selection", program_check);
    }
}

/// Bind the selected codec through `ryo_query::factory::new` before measuring the load or an inner
/// encoder.
fn register<T>(suite: &mut Suite<impl Write>, persisted: &Path) -> Result<(), ReplayError>
where
    T: Target + 'static,
{
    suite.run_with::<PackReplay<T, _>, _>(persisted, |root| {
        let kit = T::kit(root);
        move |directory, calls, shapes_check| {
            let config = QueryConfig {
                cache: CacheSelection::Discard,
                pack_cache: PackCacheSelection::Explicit {
                    directory,
                    build: QueryBuildTag("build-v1".to_owned()),
                },
                corpus: CorpusSelection::Memory {
                    files: vec![MemoryFile {
                        path: FilePath::from("sample.sample".to_owned()),
                        data: Bytes::from(b"entry\n".to_vec()),
                        permission: ExecutableMode::PosixNotExecutable,
                    }],
                    inventory: GivenProjectInventory::default(),
                },
                scheduler: SchedulerSelection::Sequential,
                session_report: SessionReportSelection::Off,
                ..QueryConfig::default()
            };
            let (uc, _scans) = fixtures::build_replay_use_case_with_snapshots(
                Counted {
                    loader: fixtures::real_loader(),
                    calls,
                    shapes_check: Arc::clone(&shapes_check),
                },
                (SampleLanguage::new(), SampleLanguage::new()),
                InspectingSnapshots {
                    inner: snapshots::program_snapshots(kit.clone()),
                    shapes_check,
                },
                config,
                None,
                kit,
            );
            uc
        }
    })
}

/// Register the persisted cache cases and each participating encoder.
pub(crate) fn run_persisted(suite: &mut Suite<impl Write>) -> Result<(), ReplayError> {
    let persisted = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/load/persisted"),
    );
    register::<LoadMiss>(suite, &persisted)?;
    register::<LoadHit>(suite, &persisted)?;
    register::<Selected<12>>(suite, &persisted)?;
    register::<Selected<13>>(suite, &persisted)?;
    register::<Selected<0>>(suite, &persisted)?;
    register::<Selected<1>>(suite, &persisted)?;
    register::<Selected<2>>(suite, &persisted)?;
    register::<Selected<3>>(suite, &persisted)?;
    register::<Selected<4>>(suite, &persisted)?;
    register::<Selected<5>>(suite, &persisted)?;
    register::<Selected<6>>(suite, &persisted)?;
    register::<Selected<7>>(suite, &persisted)?;
    register::<Selected<8>>(suite, &persisted)?;
    register::<Selected<9>>(suite, &persisted)?;
    register::<Selected<10>>(suite, &persisted)?;
    register::<Selected<11>>(suite, &persisted)?;
    Ok(())
}
