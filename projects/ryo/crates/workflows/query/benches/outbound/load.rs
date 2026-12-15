//! Replay corpus loads, cold compilation and restoration through the programs adapter.

use crate::fixtures::real_loader;
use crate::load_queries::real_ryoql_for_rule;
use crate::outbound::corpus::memory::{
    CorpusFixture, InnerOff, expected_lines, load_corpus, matches_rows,
};
use instrumentation::Instruments;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    BoundOperationSnapshot, CandidatesSnapshot, Comparator, MatcherPlanSnapshot,
    MultiplicitySnapshot, OperatorCall, OptionalAdmission, OptionalPreparedStep,
    PrefixConditionSnapshot, RuleOrdinal, ScalarSnapshot, SelectionSnapshot, SnapshotWord,
};
use ryo_plan::lower::types::{RuleId, RuleRole, WrittenText};
use ryo_plan::{
    lower::errors::PlanError, lower::types::PlanLoweringError, partition::types::RuleCut,
};
use ryo_programs::{
    LinkedLanguage, LoadRequest, LoadedRules, ProgramSnapshots as _, RelationSupply, Supply, bases,
    load::interface::LoadServicePort, program_emit,
};
use ryo_programs::{ProgramsSnapshotFault, RuleRefusal, program_cut};
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::load::factory::programs_with_blake3_cache;
use ryo_query::outbound::load::interface::LoadOutboundPort as _;
use ryo_query::outbound::load::types::{
    LoadGroup, LoadGroups, LoadPack, LoadRule, PackBuild, PackBuildIdentity, PackCacheDirectory,
    PackCacheLocation, PackCachePolicy,
};
use ryo_relations::{
    catalog::types::Relation,
    description::types::{KindVocabulary, KindWord, LanguageName},
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new;
use ryo_ryoql::{QueryText, RuleText};
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

/// The captured rules, independent of the input text passed to the real loader.
#[derive(Eq, PartialEq)]
pub(crate) struct LoadExpected {
    /// Descriptor order determines the original rule ordinals.
    queries: Vec<String>,
    /// Summary from the reference run.
    summary: Vec<String>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for LoadExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<Owner>::change(&mut self.summary)
    }
}

/// Inspect the returned programs before reporting the number of admissions.
fn verify_programs(expected: &LoadExpected, loaded: &[LoadedRules]) -> Result<String, ReplayError> {
    let [group] = loaded else {
        return Err(ReplayError::new(format!(
            "expected one loaded group, got {}",
            loaded.len()
        )));
    };
    let mut refused = group.refused.iter();
    let mut admitted = Vec::new();
    for (index, query) in expected.queries.iter().enumerate() {
        let ordinal = RuleOrdinal::from(u32::try_from(index).expect("small rule fixture"));
        if query == "???" {
            if !refused.next().is_some_and(|error| {
                error.rule == ordinal && matches!(&error.refusal,
                    RuleRefusal::Plan(PlanError::Unplanned(PlanLoweringError::Unread(reason))) if !reason.as_ref().is_empty()
                )
            }) {
                return Err(ReplayError::new(format!("missing parse refusal for {ordinal:?}")));
            }
            continue;
        }
        let (relation, subject, cut) = match query.as_str() {
            "filesystem.line-count" => ("filesystem.line-count", "lines", RuleCut::FileLocal),
            "cross_file" => ("filesystem.file", "path", RuleCut::ProjectOnly),
            other => return Err(ReplayError::new(format!("unknown load fixture {other}"))),
        };
        let emit = program_emit(&group.programs, ordinal);
        let inputs = bases(&group.programs, ordinal);
        let actual_cut = program_cut(&group.programs, ordinal);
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
    match ryo_programs::ProgramSnapshotService::new(
        ryo_operators::factory::new(InnerOff, {
            use ryo_table::table::interface::TableServicePort as _;
            use ryo_tree::trees::interface::TreesServicePort as _;
            let tables = ryo_table::factory::new(
                instrumentation::Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            );
            ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                .lookup()
                .clone()
        })
        .snapshots(),
        ryo_symbols::factory::new(InnerOff),
        InnerOff,
    )
    .snapshot_programs(&group.programs)
    {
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
        "query.load\tgroups={}\tadmitted={}\trefused={}",
        loaded.len(),
        admitted.len(),
        group.refused.len()
    ))
}

/// Prepared state for [`LoadReplay`].
pub(crate) struct LoadState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `LoadOutboundPort::load` backed by the real `ryo_programs::load::interface::LoadServicePort`.
pub(crate) struct LoadReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for LoadReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.load");
    type Prepared = LoadState<I>;
    type Expected = LoadExpected;
    type Output<'a>
        = Result<Vec<LoadedRules>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.load\t")?;
        let expected = LoadExpected {
            queries: fixture
                .rules
                .iter()
                .map(|spec| spec.query.clone())
                .collect(),
            summary: expected,
        };
        Ok(Preparation {
            prepared: LoadState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let real_loader = real_loader();
        let adapter = programs_load(real_loader, state.kit.clone());
        let catalog = query_module_catalog_try_new(Vec::new())
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut owned_ids = Vec::with_capacity(state.fixture.rules.len());
        let mut owned_texts = Vec::with_capacity(state.fixture.rules.len());
        for spec in &state.fixture.rules {
            let id = RuleId::try_from(WrittenText::from(spec.id.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            owned_ids.push(id);
            let source = real_ryoql_for_rule(&spec.query)
                .ok_or_else(|| ReplayError::new(format!("unknown fixture query {}", spec.query)))?;
            owned_texts.push(RuleText::Written(QueryText::from(source.to_owned())));
        }
        let rules: Vec<LoadRule<'_>> = owned_ids
            .iter()
            .zip(owned_texts.iter())
            .enumerate()
            .map(|(ix, (rule, text))| LoadRule {
                rule,
                role: RuleRole::Emits,
                text,
                parameters: &[],
                observes: &[],
                ordinal: RuleOrdinal::from(u32::try_from(ix).unwrap_or(u32::MAX)),
                tables: &[],
            })
            .collect();
        let pack = [LoadPack {
            modules: &catalog,
            rules: &rules,
        }];
        let group = [LoadGroup {
            packs: &pack,
            hosted: &[],
            languages: &[],
        }];
        Ok(adapter.load(LoadGroups { groups: &group }))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual.and_then(|groups| verify_programs(expected, &groups)) {
            Ok(row) => matches_rows(checks, "query.load summary", &expected.summary, &[row]),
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

/// Observe the complete cold load.
struct LoadMiss;
impl Target for LoadMiss {
    type Kit = RecordingKit;
    const OPERATION: OperationId = OperationId::new("query.load.miss");
    const START: Start = Start::Cold;
    fn kit(root: RecordingKit) -> Self::Kit {
        root
    }
}

/// Observe the complete warm load.
struct LoadHit;
impl Target for LoadHit {
    type Kit = RecordingKit;
    const OPERATION: OperationId = OperationId::new("query.load.hit");
    const START: Start = Start::Warm;
    fn kit(root: RecordingKit) -> Self::Kit {
        root
    }
}

/// An isolated dispatch in the selected load, indexed into the owner table below.
struct Selected<const INDEX: usize>;
impl<const INDEX: usize> Selected<INDEX> {
    /// Resolve the operation and point together at compile time.
    const OWNER: (&'static str, &'static str, Start) =
        *OWNERS.split_at(INDEX).1.first().expect("registered owner");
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
        "ryo_query::outbound::load::adapters::programs::concepts::pack_key::service::compute_group_key",
        Start::Cold,
    ),
    (
        "query.pack.payload",
        "ryo_query::outbound::load::adapters::programs::concepts::program_codec::service::encode_programs_payload",
        Start::Cold,
    ),
    (
        "query.pack.plan",
        "ryo_query::outbound::load::adapters::programs::concepts::prepared_codec::service::enc_prepared",
        Start::Cold,
    ),
    (
        "query.pack.pool",
        "ryo_query::outbound::load::adapters::programs::concepts::pack_wire::service::writer_with_bytes",
        Start::Cold,
    ),
    (
        "query.pack.prefix",
        "ryo_query::outbound::load::adapters::programs::concepts::prefix_codec::service::enc_prefix",
        Start::Cold,
    ),
    (
        "query.pack.filter",
        "ryo_query::outbound::load::adapters::programs::concepts::prefix_pattern_codec::service::enc_node_filter",
        Start::Cold,
    ),
    (
        "query.pack.shapes",
        "ryo_query::outbound::load::adapters::programs::concepts::operator_codec::service::enc_shapes",
        Start::Cold,
    ),
    (
        "query.pack.selection",
        "ryo_query::outbound::load::adapters::programs::concepts::step_codec::service::enc_selection",
        Start::Cold,
    ),
    (
        "query.pack.prepared-calls",
        "ryo_query::outbound::load::adapters::programs::concepts::call_codec::service::enc_prepared_calls",
        Start::Cold,
    ),
    (
        "query.pack.prepared-select",
        "ryo_query::outbound::load::adapters::programs::concepts::call_args_codec::service::enc_prepared_select",
        Start::Cold,
    ),
    (
        "query.pack.catalog-calls",
        "ryo_query::outbound::load::adapters::programs::concepts::call_codec::service::enc_catalog_calls",
        Start::Cold,
    ),
    (
        "query.pack.catalog-select",
        "ryo_query::outbound::load::adapters::programs::concepts::call_args_codec::service::enc_catalog_select",
        Start::Cold,
    ),
    (
        "query.pack.frame-write",
        "ryo_query::outbound::load::adapters::programs::concepts::frame_codec::service::encode_pack",
        Start::Cold,
    ),
    (
        "query.pack.frame-read",
        "ryo_query::outbound::load::adapters::programs::concepts::frame_codec::service::decode_pack",
        Start::Warm,
    ),
];

/// Measure `query.pack.key`.
type GroupKey = Selected<0>;
/// Measure `query.pack.payload`.
type ProgramPayload = Selected<1>;
/// Measure `query.pack.plan`.
type PreparedPlan = Selected<2>;
/// Measure `query.pack.pool`.
type BytePool = Selected<3>;
/// Measure `query.pack.prefix`.
type SyntaxPrefix = Selected<4>;
/// Measure `query.pack.filter`.
type NodeFilter = Selected<5>;
/// Measure `query.pack.shapes`.
type ShapePool = Selected<6>;
/// Measure `query.pack.selection`.
type BoundSelection = Selected<7>;
/// Measure `query.pack.prepared-calls`.
type PreparedCalls = Selected<8>;
/// Measure `query.pack.prepared-select`.
type PreparedSelect = Selected<9>;
/// Measure `query.pack.catalog-calls`.
type CatalogCalls = Selected<10>;
/// Measure `query.pack.catalog-select`.
type CatalogSelect = Selected<11>;
/// Measure the complete conversion from programs into a checksummed frame.
type FrameWrite = Selected<12>;
/// Measure the complete conversion from frame into restored programs, excluding disk I/O.
type FrameRead = Selected<13>;

/// Count real compilations independently of reported cache outcomes.
struct Counted<L> {
    /// Real parser, lowerer and planner.
    loader: L,
    /// Calls observed by the verifier.
    calls: Arc<AtomicUsize>,
}
impl<L: LoadServicePort> LoadServicePort for Counted<L> {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.loader.load(request)
    }
}

/// Materialized request and cache location.
struct Request<I> {
    /// Temporary cache kept alive until verification completes.
    root: TempDir,
    /// Captured query.
    text: RuleText,
    /// Location passed to the ordinary cache factory.
    directory: PackCacheDirectory,
    /// Number of compilations.
    calls: Arc<AtomicUsize>,
    /// Root recorder or selected production point.
    kit: I,
}

/// Independent reference retained across the measured load.
#[derive(Eq, PartialEq)]
struct Expected {
    /// Pinned cache filename.
    filename: String,
    /// Complete frame from the reference build.
    frame: Vec<u8>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for Expected {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<Owner>::change(&mut self.frame)
    }
}

impl Expected {
    /// Verify the persisted effect even when a load returns the correct in-memory program.
    fn persisted<I>(&self, start: Start, request: &Request<I>) -> Result<(), ReplayError> {
        let expected_calls = match start {
            Start::Cold => 1,
            Start::Warm => 0,
        };
        if request.calls.load(Ordering::Relaxed) != expected_calls {
            return Err(ReplayError::new("wrong number of real compiler calls"));
        }
        let mut entries = std::fs::read_dir(request.root.path().join("packs"))?;
        let file = entries
            .next()
            .transpose()?
            .ok_or_else(|| ReplayError::new("missing pack"))?;
        if entries.next().is_some()
            || file.file_name() != std::ffi::OsStr::new(&self.filename)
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

/// Independent projection, access path and predicate from input.ryoql.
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
            column(0, CellKind::Node),
            column(1, CellKind::Symbol),
            column(2, CellKind::Symbol),
            column(3, CellKind::File),
            column(4, CellKind::Span),
        ],
        select_condition: ScalarSnapshot::Compare(
            Comparator::Equal,
            Box::new(column(1, CellKind::Symbol)),
            Box::new(ScalarSnapshot::Value(CellKind::Symbol, word)),
        ),
        select_multiplicity: MultiplicitySnapshot::All,
    })
}

/// The pinned rule emits file keyed by span from one prepared syntax selection.
fn check_program(groups: &[LoadedRules]) -> Result<(), ReplayError> {
    let [group] = groups else {
        return Err(ReplayError::new("expected one pack group"));
    };
    let snapshot = ryo_programs::ProgramSnapshotService::new(
        ryo_operators::factory::new(instrumentation::Off, {
            use ryo_table::table::interface::TableServicePort as _;
            use ryo_tree::trees::interface::TreesServicePort as _;
            let tables = ryo_table::factory::new(
                instrumentation::Off,
                ryo_table::row_lookup::types::IndexSpare::default(),
            );
            ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                .lookup()
                .clone()
        })
        .snapshots(),
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    )
    .snapshot_programs(&group.programs)
    .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let ordinal = RuleOrdinal::from(0_u32);
    if !group.refused.is_empty()
        || !matches!(snapshot.admitted_index.as_slice(), [entry] if entry.rule==ordinal && usize::from(entry.index)==0)
        || !matches!(snapshot.emit_index.as_slice(), [entry] if entry.rule==ordinal && usize::from(entry.index)==0)
    {
        return Err(ReplayError::new("wrong pack admissions"));
    }
    let emit = program_emit(&group.programs, ordinal);
    if emit.subject.as_ref() != "file"
        || !matches!(emit.key.as_slice(), [key] if key.as_ref()=="span")
        || !matches!(bases(&group.programs,ordinal), [base] if base.name.as_ref()=="syntax-tree")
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
    let spelling: &[u8] = &ryo_programs::symbols(&group.programs)[TextId::from(ENTRY)];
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

/// Run a single load from the materialized request.
fn load<I>(state: &Request<I>) -> Result<Vec<LoadedRules>, ReplayError>
where
    I: Instruments,
{
    let adapter = programs_with_blake3_cache(
        Counted {
            loader: real_loader(),
            calls: Arc::clone(&state.calls),
        },
        ryo_relations::CatalogService,
        ryo_programs::ProgramSnapshotService::new(
            ryo_operators::factory::new(state.kit.clone(), {
                use ryo_table::table::interface::TableServicePort as _;
                use ryo_tree::trees::interface::TreesServicePort as _;
                let tables = ryo_table::factory::new(
                    instrumentation::Off,
                    ryo_table::row_lookup::types::IndexSpare::default(),
                );
                ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                    .lookup()
                    .clone()
            })
            .snapshots(),
            ryo_symbols::factory::new(state.kit.clone()),
            state.kit.clone(),
        ),
        PackCachePolicy::Enabled(PackCacheLocation {
            directory: state.directory.clone(),
            build: PackBuild::Explicit(PackBuildIdentity::from("build-v1")),
        }),
        state.kit.clone(),
    );
    let catalog = query_module_catalog_try_new(Vec::new())
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let id = RuleId::try_from(WrittenText::from("rule_a".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let rules = [LoadRule {
        rule: &id,
        role: RuleRole::Emits,
        text: &state.text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let packs = [LoadPack {
        modules: &catalog,
        rules: &rules,
    }];
    let languages = [LinkedLanguage {
        vocabulary: KindVocabulary {
            language: LanguageName::from("sample".to_owned()),
            kinds: vec![
                KindWord::from("entry".to_owned()),
                KindWord::from("comment".to_owned()),
            ],
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: vec![RelationSupply {
            relation: Relation::SyntaxTree,
            supply: Supply::Tree,
        }],
        declares: Vec::new(),
    }];
    let groups = [LoadGroup {
        packs: &packs,
        hosted: &[],
        languages: &languages,
    }];
    Ok(adapter.load(LoadGroups { groups: &groups }))
}

/// Reuse one historical pack across separately timed owners.
struct PackReplay<T>(PhantomData<T>);
impl<T: Target> ReplayCase<RecordingKit> for PackReplay<T> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = Request<T::Kit>;
    type Expected = Expected;
    type Output<'a> = (Result<Vec<LoadedRules>, ReplayError>, &'a Request<T::Kit>);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let line = |name: &str| {
            std::str::from_utf8(capture.file(name)?)
                .map_err(|err| ReplayError::new(err.to_string()))
        };
        let text = RuleText::Written(QueryText::from(line("input.ryoql")?.trim_end().to_owned()));
        let key = line("key.txt")?.trim_end();
        if key.len() != 64 || !key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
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
        Ok(Preparation {
            prepared: Request {
                text,
                directory: PackCacheDirectory::from(root.path().to_path_buf()),
                root,
                calls: Arc::new(AtomicUsize::new(0)),
                kit: T::kit(kit),
            },
            expected: Expected { filename, frame },
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (load(state), state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "persisted frame and compiler calls",
            expected.persisted(T::START, actual.1),
        );
        checks.check(
            "prepared syntax selection",
            actual.0.and_then(|groups| check_program(&groups)),
        );
    }
}

/// Register the persisted cache cases and each participating encoder.
pub(crate) fn run_persisted(
    suite: &mut ryo_replay::Suite<impl std::io::Write>,
) -> Result<(), ReplayError> {
    let persisted = Capture::manifest(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/load/persisted"),
    );
    suite.run::<PackReplay<LoadMiss>>(&persisted)?;
    suite.run::<PackReplay<LoadHit>>(&persisted)?;
    suite.run::<PackReplay<FrameWrite>>(&persisted)?;
    suite.run::<PackReplay<FrameRead>>(&persisted)?;
    suite.run::<PackReplay<GroupKey>>(&persisted)?;
    suite.run::<PackReplay<ProgramPayload>>(&persisted)?;
    suite.run::<PackReplay<PreparedPlan>>(&persisted)?;
    suite.run::<PackReplay<BytePool>>(&persisted)?;
    suite.run::<PackReplay<SyntaxPrefix>>(&persisted)?;
    suite.run::<PackReplay<NodeFilter>>(&persisted)?;
    suite.run::<PackReplay<ShapePool>>(&persisted)?;
    suite.run::<PackReplay<BoundSelection>>(&persisted)?;
    suite.run::<PackReplay<PreparedCalls>>(&persisted)?;
    suite.run::<PackReplay<PreparedSelect>>(&persisted)?;
    suite.run::<PackReplay<CatalogCalls>>(&persisted)?;
    suite.run::<PackReplay<CatalogSelect>>(&persisted)?;
    Ok(())
}
