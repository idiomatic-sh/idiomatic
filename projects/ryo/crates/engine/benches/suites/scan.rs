//! Replay and synthetic growth workloads for [`ryo_engine::ScanServicePort`].
use crate::corpus::{Branch, FixtureFile, ProjectionAnswers, PublishedRows};
use crate::fake_store::Store;
use crate::walk::{CountingSink, EmptyHost, ScanWalk};
use crate::workers::Workers;
use crate::{corpus, programs, screening, walk};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    AbsentWord, BindingLayout, BindingPlace, CompletenessParts, CrossFileServicePort, EnabledRule,
    FileAnswers, FileLanguage, Handover, JobRules, RequestPlace, RowKeeping, RuleAnswer,
    ScanBinding, ScanEnv, ScanInputs, ScanLanguage, ScanLoad, ScanParts, ScanServicePort,
    ScanTarget, ScreenRequirements, ScreenServicePort, ScreeningPassInputs, SyntaxGate,
    WholeFileOpeners, WorkerState as _,
};
use ryo_language::{
    LanguageBuild, LanguageConnection, LanguageNumber, NumberedConsumer, NumberedWalk, RootPath,
    SourcePath, SymbolTableService, Symbols, TypedReader, VisitRequest, WalkError,
    WalkFactoryServicePort,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, OperatorItems, RuleOrdinal, RunService,
    StopsService,
};
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::Programs;
use ryo_programs::bind::interface::BindServicePort;
use ryo_relations::description::types::LanguageName;
use ryo_relations::{CatalogService, TermsService};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{Count, RowNumber};
use ryo_table::tables::types::WorkerShare;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::HashMap;
use std::hint;
use std::marker::PhantomData;
use std::sync::Arc;

/// Worker store type used by scan benchmarks.
type BenchStore = Store;
/// Operator runner alias for `ScanEnv`.
type BenchRunner<O, Prefix> =
    RunService<KernelsService<CompareService<Off>, Off, O>, StopsService<Off, Prefix>, Off>;

/// Shares the immutable corpus across replay workers.
struct ScanWalkFactory<I, D>(Arc<HashMap<u32, FixtureFile>>, I, D);

impl<I: Instruments, D: Words<Instruments = I>> WalkFactoryServicePort for ScanWalkFactory<I, D> {
    type Worker = ScanWalk<I, D>;

    fn worker(&self) -> Self::Worker {
        ScanWalk(Arc::clone(&self.0), self.1.clone(), self.2.clone())
    }
}

/// Numbered walk over the immutable corpus.
type CorpusWalk<I, D, T> = NumberedWalk<ScanWalkFactory<I, D>, I, D, SymbolTableService, T>;

/// The replay fixtures include the cost of opening a fresh typed walk per captured file.
struct FreshReaderPerFile<'s, I: Instruments, D: Words<Instruments = I>, T: TreesServicePort>(
    &'s CorpusWalk<I, D, T>,
);
impl<I: Instruments, D: Words<Instruments = I>, T: TreesServicePort> TypedReader
    for FreshReaderPerFile<'_, I, D, T>
{
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        TypedReader::visit(&mut self.0.open_typed(), visit, symbols, consume)
    }
}
/// Opener creating a [`FreshReaderPerFile`] backed by [`NumberedWalk`].
struct ScanOpeners<I: Instruments, D: Words<Instruments = I>, T: TreesServicePort>(
    Arc<CorpusWalk<I, D, T>>,
);
impl<I: Instruments, D: Words<Instruments = I>, T: TreesServicePort> WholeFileOpeners
    for ScanOpeners<I, D, T>
{
    type Instruments = I;
    type Reader<'s>
        = FreshReaderPerFile<'s, I, D, T>
    where
        Self: 's;
    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        FreshReaderPerFile(&self.0)
    }
}

/// Production [`ScanEnv`] wired over measuring adapter `I`.
struct BenchScanEnv<I, D, O, T, A, Prefix, B, S>(
    PhantomData<(I, D, O, T, A, Prefix)>,
    PhantomData<(B, S)>,
);
impl<
    I,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    B: BindServicePort + 'static,
    S: ScreenServicePort + 'static,
> ScanEnv for BenchScanEnv<I, D, O, T, A, Prefix, B, S>
where
    I: Instruments,
{
    type Host = EmptyHost;
    type Project = EmptyHost;
    type Stores = Store;
    type Locate = T::Locate;
    type Openers = ScanOpeners<I, D, T>;
    type Trees = T;
    type Dictionaries = D;
    type Table = A;
    type Run = BenchRunner<O, Prefix>;
    type Bind = B;
    type PrepareScreens = S;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Keep published answers for verification outside the measured scan.
pub(crate) struct ScanObserved([u64; 7], Vec<FileAnswers<BenchStore>>);

/// Check each binding separately, including empty and partial answers.
fn verify_rows<const N: usize>(
    expected: &[(String, PublishedRows)],
    actual: &[FileAnswers<BenchStore>],
) -> Result<(), ReplayError> {
    if expected.len() != actual.len() {
        return Err(ReplayError::new("missing or extra file answers"));
    }
    for (file, ((path, want), got)) in expected.iter().zip(actual).enumerate() {
        // Only the single-binding case projects the first result. The full
        // scan must account for every binding in the independent reference.
        let expected_bindings = if N == 1 { &want[..1] } else { &want[..] };
        if expected_bindings.len() != N || got.rules.len() != N {
            return Err(ReplayError::new(format!(
                "file {file}: wrong binding count"
            )));
        }
        for (binding, (rows_expected, outcome)) in
            expected_bindings.iter().zip(&got.rules).enumerate()
        {
            let matches = match &outcome.answer {
                RuleAnswer::Empty { partial } => partial.is_empty() && rows_expected.is_empty(),
                RuleAnswer::Rows {
                    rows,
                    partial,
                    words,
                } => {
                    let dictionary = words.read();
                    partial.is_empty()
                            && !rows_expected.is_empty()
                            && usize::from(rows.width()) == 5
                            && usize::from(rows.rows()) == rows_expected.len()
                            && rows_expected.iter().zip(0_u32..).all(|(wanted, index)| {
                                matches!(dictionary.path(rows.cell(RowNumber::from(index), ColumnNumber::from(1))),ryo_engine::AnswerWord::Known(text) if text.as_ref()==path) && *wanted
                                    == [0_u32, 1, 2, 3, 4].map(|column| {
                                        u64::from(rows.cell(
                                            RowNumber::from(index),
                                            ColumnNumber::from(column),
                                        ))
                                    })
                            })
                }
                RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => false,
            };
            if !matches || outcome.binding != BindingPlace(Count::from(binding)) {
                return Err(ReplayError::new(format!(
                    "file {file} binding {binding}: projected rows disagree with capture tokens"
                )));
            }
        }
    }
    Ok(())
}

/// Prepared state `(service, programs, connection, files)` for one [`ScanReplay`] iteration.
pub(crate) struct ScanPrepared<S>(S, Programs, LanguageConnection, Vec<(String, Vec<u8>)>);

/// Install the decoded corpus in this replay's selected language openers before measurement.
pub(crate) trait ScanSetup<I> {
    /// The scanner assembled for the decoded inputs.
    type Subject: ScanServicePort<Instruments = I, Host = EmptyHost, Project = EmptyHost, Store = BenchStore>
        + 'static;
    /// Bind fixture data before the timed dispatch.
    fn prepare(
        self,
        programs: Programs,
        files: Vec<FixtureFile>,
    ) -> Result<ScanPrepared<Self::Subject>, ReplayError>;
}
impl<F, S, I> ScanSetup<I> for F
where
    F: FnOnce(Programs, Vec<FixtureFile>) -> Result<ScanPrepared<S>, ReplayError>,
    S: ScanServicePort<Instruments = I, Host = EmptyHost, Project = EmptyHost, Store = BenchStore>
        + 'static,
{
    type Subject = S;
    fn prepare(
        self,
        programs: Programs,
        files: Vec<FixtureFile>,
    ) -> Result<ScanPrepared<S>, ReplayError> {
        self(programs, files)
    }
}

/// Worker services, the planner, and separate screens for preparation and execution.
type ScanBindings<I, D, O, T, A, Prefix, B, S> = (Workers<I, D, O, T, A, Prefix>, B, [S; 2]);

/// Bind the scan worker to a planner using the worker's own dictionary services.
pub(crate) fn bind_scan<I, D, O, T, A, Prefix>(
    workers: Workers<I, D, O, T, A, Prefix>,
) -> impl ScanSetup<I> + 'static
where
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    I: Instruments,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
{
    let binder = screening::build_binder(workers.unmeasured.clone(), workers.dictionaries.clone());
    let screens = std::array::from_fn(|_| {
        screening::build_screen_service(
            workers.unmeasured.clone(),
            Off,
            screening::build_exact_service(Off),
        )
    });
    move |programs: Programs, files: Vec<FixtureFile>| {
        build_scan_state(programs, files, (workers, binder, screens))
    }
}

/// Builds a [`ScanPrepared`] harness from decoded corpus files and measuring kit `kit`.
fn build_scan_state<I, D, O, T, A, Prefix, B, S>(
    programs: Programs,
    raw: Vec<FixtureFile>,
    kit: ScanBindings<I, D, O, T, A, Prefix, B, S>,
) -> Result<
    ScanPrepared<
        impl ScanServicePort<Instruments = I, Host = EmptyHost, Project = EmptyHost, Store = BenchStore>
        + 'static,
    >,
    ReplayError,
>
where
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    B: BindServicePort + 'static,
    S: ScreenServicePort + 'static,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    I: Instruments,
{
    let (
        Workers {
            prefix,
            kit,
            dictionaries,
            unmeasured,
            trees,
            table,
        },
        binder,
        [screen, preparation],
    ) = kit;
    let (mut map, mut files) = (
        HashMap::with_capacity(raw.len()),
        Vec::with_capacity(raw.len()),
    );
    for (idx, file) in raw.into_iter().enumerate() {
        files.push((file.path.clone(), file.source.clone()));
        let _old = map.insert(u32::try_from(idx).unwrap_or(u32::MAX), file);
    }
    let shared_map = Arc::new(map);
    let walk_arc = Arc::new(
        NumberedWalk::try_from((
            ScanWalkFactory(Arc::clone(&shared_map), kit.clone(), dictionaries.clone()),
            dictionaries.clone(),
            || SymbolTableService,
            kit.clone(),
            trees.clone(),
        ))
        .map_err(|err| ReplayError::new(err.to_string()))?,
    );
    let conn_walk = NumberedWalk::try_from((
        ScanWalkFactory(shared_map, kit.clone(), dictionaries.clone()),
        dictionaries.clone(),
        || SymbolTableService,
        kit.clone(),
        trees.clone(),
    ))
    .map_err(|err| ReplayError::new(err.to_string()))?;
    let conn = LanguageConnection::new(
        LanguageName::from("corpus".to_owned()),
        LanguageBuild::from("1".to_owned()),
        conn_walk,
        EmptyHost,
    );
    let svc =
        ryo_engine::factory::new(
            ScanParts::<BenchScanEnv<I, D, O, T, A, Prefix, B, S>, _, _> {
                pass: ryo_engine::factory::new(ScreeningPassInputs {
                    screen,
                    symbols: SymbolTableService,
                    dictionaries: dictionaries.clone(),
                    table: table.clone(),
                    lookup: trees.lookup().clone(),
                    instruments: kit.clone(),
                })
                .screening_pass(),
                completeness: CompletenessParts {
                    runner: screening::build_run_service(unmeasured.clone(), prefix),
                    classifier: ryo_engine::factory::new(CompletenessInputs {
                        operators: OperatorCatalogService::new(OperatorItems::all(), Off),
                        instruments: kit.clone(),
                    })
                    .completeness(),
                },
                stores: Store::default(),
                bind: binder,
                prepare_screens: preparation,
                locate: trees.locate(),
                catalog: CatalogService,
                terms: TermsService,
                symbols: SymbolTableService,
                openers: ScanOpeners(walk_arc),
                trees,
                table,
                dictionaries: dictionaries.clone(),
                instruments: kit,
            },
        )
        .scan();
    Ok(ScanPrepared(svc, programs, conn, files))
}

/// Opens a shared scan session and executes `body` with `(service, scratch)`.
fn with_session<S, Out>(
    state: &ScanPrepared<S>,
    programs: &Programs,
    rule_ords: &[u32],
    body: impl for<'s> FnOnce(&'s S, &mut S::Scratch<'s>) -> Out,
) -> Out
where
    S: ScanServicePort<Store = BenchStore, Host = EmptyHost, Project = EmptyHost>,
{
    let reqs = ScreenRequirements::for_programs(programs);
    let loads = [ScanLoad {
        programs,
        requirements: &reqs,
    }];
    let bindings: Vec<_> = rule_ords
        .iter()
        .map(|&ord| ScanBinding {
            load: Count::from(0),
            rule: RuleOrdinal::from(ord),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        })
        .collect();
    let places: Vec<_> = (0_usize..bindings.len())
        .map(|idx| BindingPlace(Count::from(idx)))
        .collect();
    let (kinds, fields) = screening::screen_vocab();
    let (linked, screen_lang) = (
        screening::bench_linked_language(),
        screening::bench_screen_language(&kinds, &fields),
    );
    let langs = [ScanLanguage {
        connection: &state.2,
        linked: &linked,
        screen: &screen_lang,
    }];
    let targets = [ScanTarget {
        language: FileLanguage::Claimed(LanguageNumber::from(0)),
        bindings: &places,
    }];
    let paths: Vec<_> = state
        .3
        .iter()
        .map(|(path, _)| SourcePath::from(path.as_str()))
        .collect();
    let shared = state.0.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &langs,
        targets: &targets,
        paths: &paths,
        hosted: &[],
    });
    let mut scratch = state
        .0
        .open(&shared, WorkerShare(Count::from(1)), JobRules(&places));
    let _open_counters = scratch.open_counters();
    let out = body(&state.0, &mut scratch);
    scratch.close();
    out
}

/// Runs `ScanService` over two worker shards for split Rule 2 into two authentic [`Handover`]s.
pub(crate) fn carry_files_into_handovers<I, D, O, T, A, Prefix>(
    kit: Workers<I, D, O, T, A, Prefix>,
    present: &str,
    raw: &[FixtureFile],
    programs: &Programs,
    cross_file: &impl CrossFileServicePort<Store = BenchStore, Instruments = I>,
) -> Result<Vec<Handover<BenchStore>>, ReplayError>
where
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    I: Instruments,
{
    let state = bind_scan(kit).prepare(programs::build_engine_programs(present), raw.to_vec())?;
    let place = BindingPlace(Count::from(0));
    let enabled = [0_u32, 1].map(|req| EnabledRule {
        binding: place,
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(req),
    });
    let (obs, root, mut findings) = (
        EmptyHost,
        RootPath::from("/repo".to_owned()),
        FileAnswers::default(),
    );
    let (dict, mid) = (ryo_programs::symbols(programs), state.3.len().div_ceil(2));
    let (left, right) = state.3.split_at_checked(mid).unwrap_or((&state.3, &[]));
    Ok(with_session(&state, programs, &[2], |svc, scratch| {
        [(0_usize, left), (mid, right)]
            .into_iter()
            .map(|(start_idx, slice)| {
                let mut handover = cross_file.handover(dict, AbsentWord::Missing, &[]);
                for (off, (path, bytes)) in slice.iter().enumerate() {
                    findings.rules.clear();
                    let file = walk::mk_scan_file(
                        start_idx.saturating_add(off),
                        path,
                        bytes,
                        &enabled,
                        &obs,
                        &root,
                    );
                    let _scanned = svc.scan(
                        file,
                        scratch,
                        &mut findings,
                        &mut cross_file.file(&mut handover),
                    );
                }
                handover
            })
            .collect()
    }))
}

/// Runs one `share` + `open` + `scan` batch over all 3 rules, optionally inside `bencher`.
fn run_scan_all<S, const N: usize>(
    state: &ScanPrepared<S>,
    bencher: Option<Bencher<'_, '_>>,
) -> ScanObserved
where
    S: ScanServicePort<Store = BenchStore, Host = EmptyHost, Project = EmptyHost>,
{
    let enabled = std::array::from_fn::<_, N, _>(|idx| EnabledRule {
        binding: BindingPlace(Count::from(idx)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::EveryRow,
        request: RequestPlace::from(0),
    });
    let (obs_host, root, mut findings) = (
        EmptyHost,
        RootPath::from("/repo".to_owned()),
        FileAnswers::default(),
    );
    let ordinals = std::array::from_fn::<_, N, _>(|idx| u32::try_from(idx).unwrap_or(u32::MAX));
    with_session(state, &state.1, &ordinals, |svc, scratch| {
        let retain = bencher.is_none();
        let mut run_once = || {
            let mut answers = Vec::new();
            let (mut sink, mut obs) = (CountingSink::default(), [0_u64; 7]);
            for (idx, (path, bytes)) in state.3.iter().enumerate() {
                findings.rules.clear();
                let file = walk::mk_scan_file(idx, path, bytes, &enabled, &obs_host, &root);
                let scanned = svc.scan(file, scratch, &mut findings, &mut sink);
                obs[0] = obs[0].saturating_add(1);
                obs[2] = obs[2].saturating_add(u64::from(scanned.counters.certified));
                obs[3] = obs[3].saturating_add(u64::from(scanned.counters.productive));
                obs[4] = obs[4].saturating_add(u64::from(scanned.counters.skipped));
                for outcome in &findings.rules {
                    if let RuleAnswer::Rows { rows, .. } = &outcome.answer {
                        obs[1] = obs[1]
                            .saturating_add(u64::try_from(usize::from(rows.rows())).unwrap_or(0));
                    }
                }
                if retain {
                    answers.push(std::mem::take(&mut findings));
                }
            }
            obs[5] = sink.1;
            obs[6] = sink.0;
            ScanObserved(obs, answers)
        };
        if let Some(bench) = bencher {
            bench.bench_local(|| hint::black_box(run_once()));
            ScanObserved([0; 7], Vec::new())
        } else {
            run_once()
        }
    })
}

/// Replay `ScanService` (`share`, `open`, `scan`) across the four standard corpora.
pub(crate) struct ScanReplay<const N: usize = 3>;
impl<I, Setup, const N: usize> ReplayCase<I, Setup> for ScanReplay<N>
where
    I: Instruments,
    Setup: ScanSetup<I>,
{
    const OPERATION: OperationId = if N == 1 {
        OperationId::new("engine.scan.rule.coverage")
    } else {
        OperationId::new("engine.scan.visit_and_publish")
    };
    type Prepared = ScanPrepared<Setup::Subject>;
    type Expected = ScanExpected;
    type Output<'a>
        = ScanObserved
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: Setup,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if N == 1 {
            let (word, file) = corpus::select_file(capture, Branch::Match)?;
            let rows = corpus::expected_rows(&file, 0, word.as_bytes())?;
            let published =
                u64::try_from(rows[0].len()).map_err(|err| ReplayError::new(err.to_string()))?;
            return Ok(Preparation {
                expected: ProjectionAnswers {
                    counts: [1, published, 1, 1, 0, 0, 0],
                    rows: vec![(file.path.clone(), rows)],
                },
                prepared: kit.prepare(programs::build_engine_programs(&word), vec![file])?,
            });
        }
        let fixture = corpus::decode_capture(capture)?;
        corpus::check_ops(
            capture,
            <Self as ReplayCase<I, Setup>>::OPERATION,
            fixture.files.len(),
        )?;
        let exp = fixture.expected;
        let rows = fixture
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| {
                corpus::expected_rows(file, index, fixture.present_word.as_bytes())
                    .map(|rows| (file.path.clone(), rows))
            })
            .collect::<Result<_, _>>()?;
        Ok(Preparation {
            prepared: kit.prepare(
                programs::build_engine_programs(&fixture.present_word),
                fixture.files,
            )?,
            expected: ProjectionAnswers {
                counts: [exp[5], exp[6], exp[7], exp[8], exp[9], exp[10], exp[11]],
                rows,
            },
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_scan_all::<_, N>(state, None)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        const NAMES: [&str; 7] = [
            "scan-files",
            "scan-published-rows",
            "scan-certified",
            "scan-productive",
            "scan-skipped",
            "scan-carried-frontiers",
            "scan-carried-blocks",
        ];
        corpus::check_all(checks, &NAMES, &expected.counts, &actual.0);
        checks.check(
            "scan-projected-rows",
            verify_rows::<N>(&expected.rows, &actual.1),
        );
    }
}

/// Divan growth workload timing `ScanService::scan` over `count` files with reused scratch.
pub(crate) fn visit_and_publish(bencher: Bencher<'_, '_>, count: u32) {
    let raw: Vec<FixtureFile> = (0_u32..count)
        .map(|idx| corpus::synthetic_file(idx, "target"))
        .collect();
    if let Ok(state) =
        bind_scan(crate::workers::bind(Off)).prepare(programs::build_engine_programs("target"), raw)
    {
        let _ignored = run_scan_all::<_, 3>(&state, Some(bencher));
    }
}

/// The pinned batch totals and per-file projection from the original syntax events.
type ScanExpected = ProjectionAnswers<PublishedRows, 7>;

/// Prepared component replay for a single selected scan branch.
type BranchPreparation<S> = Result<Preparation<ScanPrepared<S>, ScanExpected>, ReplayError>;

/// One file with both local projections certified or the filtered projection skipped.
pub(crate) fn branch_case<Setup>(
    capture: &Capture,
    kit: Setup,
    branch: Branch,
) -> BranchPreparation<Setup::Subject>
where
    Setup: ScanSetup<ComponentKit>,
{
    let (word, file) = corpus::select_file(capture, branch)?;
    let rows = corpus::expected_rows(&file, 0, word.as_bytes())?;
    let published = u64::try_from(rows[0].len() + rows[1].len())
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let counts = match branch {
        Branch::Match => [1, published, 2, 3, 0, 1, 1],
        Branch::Miss => [1, published, 1, 2, 1, 1, 1],
        Branch::Recovered => {
            return Err(ReplayError::new("scan walk declares complete syntax"));
        }
    };
    let expected = ProjectionAnswers {
        counts,
        rows: vec![(file.path.clone(), rows)],
    };
    Ok(Preparation {
        prepared: kit.prepare(programs::build_engine_programs(&word), vec![file])?,
        expected,
    })
}

/// Replay the non-certifiable lower(name) expression, including real row location.
pub(crate) fn folded_case<Setup>(capture: &Capture, kit: Setup) -> BranchPreparation<Setup::Subject>
where
    Setup: ScanSetup<ComponentKit>,
{
    let (word, file) = corpus::select_file(capture, Branch::Match)?;
    let mut folded = file.clone();
    folded.source.make_ascii_lowercase();
    let rows = corpus::expected_rows(&folded, 0, word.to_ascii_lowercase().as_bytes())?;
    let published = u64::try_from(rows[0].len() + rows[1].len())
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let counts = [1, published, 1, 3, 0, 1, 1];
    Ok(Preparation {
        expected: ProjectionAnswers {
            counts,
            rows: vec![(file.path.clone(), rows)],
        },
        prepared: kit.prepare(programs::build_folded_programs(&word), vec![file])?,
    })
}
