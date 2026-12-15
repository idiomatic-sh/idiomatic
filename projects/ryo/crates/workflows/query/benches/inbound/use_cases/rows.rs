//! Replay the `rows` inbound use case across all four corpora and measure paired N/4N growth.
use crate::application::pipeline;
use crate::application::pipeline::{ReplayProgramsLoad, ReplayProjector, ReplayScan};
use crate::fake_store::Store;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::{CorpusFixture, InnerOff};
use divan::Bencher;
use instrumentation::Instruments;
use ryo_engine::CrossFileServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_language::{Dictionaries, LanguagePortService, Languages, RootPath, SymbolTableService};
use ryo_query::domain::decode::types::RowLimit;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::inbound::use_cases::rows::types::{RowsEnv, RowsPorts};
use ryo_query::outbound::cache::factory as cache_factory;
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{BuildIdentity, CacheBuild, CacheDirectory, CacheLocation};
use ryo_query::outbound::corpus::factory as corpus_factory;
use ryo_query::outbound::corpus::interface::CorpusOutboundPort;
use ryo_query::outbound::corpus::types::SkippedDirectories;
use ryo_query::outbound::load::factory as load_factory;
use ryo_query::outbound::load::interface::LoadOutboundPort;
use ryo_query::outbound::memory::factory as memory_factory;
use ryo_query::outbound::memory::interface::MemoryOutboundPort;
use ryo_query::outbound::memory::types::{BudgetBasisPoints, MemoryBudget};
use ryo_query::outbound::path_globs::factory as path_globs_factory;
use ryo_query::outbound::path_globs::interface::PathGlobsOutboundPort;
use ryo_query::outbound::query_headings::factory as query_headings_factory;
use ryo_query::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use ryo_query::outbound::refusal::factory as refusal_factory;
use ryo_query::outbound::refusal::interface::RefusalOutboundPort;
use ryo_query::outbound::scheduler::factory as scheduler_factory;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::factory::CheckSessionLineConnection;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;
use ryo_query::{RequestHosts, RunRequest};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::marker::PhantomData;
use std::path::Path;
use tempfile::TempDir;

/// Grouped phantom marker for [`ReplayRowsEnv`].
type RowsEnvMarker<L, C, G, K, R, F, S, M, H, I> =
    PhantomData<(fn() -> (L, C, G, K, R), fn() -> (F, S, M, H, I))>;

/// Concrete `RowsEnv` over replay doubles and real adapters.
struct ReplayRowsEnv<Coordinator, D, L, C, G, K, R, F, S, M, H, I>(
    RowsEnvMarker<L, C, G, K, R, F, S, M, H, I>,
    PhantomData<(Coordinator, D)>,
);

impl<
    Coordinator: CrossFileServicePort<
            Instruments = I,
            Stores = Store,
            Store = Store,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = ReplayProjector<I>,
        >,
    D: Dictionaries<Instruments = I>,
    L,
    C,
    G,
    K,
    R,
    F,
    S,
    M,
    H,
    I,
> RowsEnv for ReplayRowsEnv<Coordinator, D, L, C, G, K, R, F, S, M, H, I>
where
    L: LoadOutboundPort + 'static,
    C: CorpusOutboundPort + 'static,
    G: PathGlobsOutboundPort + 'static,
    K: CacheOutboundPort + 'static,
    R: SessionReportOutboundPort + 'static,
    F: RefusalOutboundPort + 'static,
    S: SchedulerOutboundPort + 'static,
    M: MemoryOutboundPort + 'static,
    H: QueryHeadingsOutboundPort + 'static,
    I: Instruments,
{
    type Scan = ReplayScan<I, D>;
    type CrossFile = Coordinator;
    type Language = LanguagePortService<I>;
    type Load = L;
    type Corpus = C;
    type PathGlobs = G;
    type Cache = K;
    type SessionReport = R;
    type Refusal = F;
    type Scheduler = S;
    type Memory = M;
    type Headings = H;
    type Instruments = I;
}

/// Bind a complete row reader before starting its replay.
pub(crate) fn bind_rows<I>(root: &Path, cache_dir: &Path, kit: I) -> impl RowsUseCase + use<I>
where
    I: Instruments + 'static,
{
    let root_str = root.to_string_lossy().into_owned();
    let conn = CheckSessionLineConnection::new();
    ryo_query::factory::new((
        RowsPorts::<ReplayRowsEnv<_, _, _, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: pipeline::replay_cross_file(
                ryo_engine::factory::new(kit.clone()).budget(),
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: LanguagePortService::new(Languages::default(), kit.clone()),
            load: load_factory::programs(ReplayProgramsLoad, kit.clone()),
            corpus: corpus_factory::ignore(
                RootPath::from(root_str),
                Vec::new(),
                SkippedDirectories::default(),
                kit.clone(),
            ),
            path_globs: path_globs_factory::globset(kit.clone()),
            cache: cache_factory::file(
                CacheLocation {
                    directory: CacheDirectory::from(cache_dir.to_path_buf()),
                    build: CacheBuild::Explicit(BuildIdentity::from("replay-rows")),
                },
                kit.clone(),
            ),
            session_report: session_report_factory::check_session_line(conn, kit.clone()),
            refusal: refusal_factory::unspanned(kit.clone()),
            scheduler: scheduler_factory::sequential(kit.clone()),
            memory: memory_factory::sysinfo(
                MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(9999_u16)),
                kit.clone(),
            ),
            headings: query_headings_factory::empty(kit.clone()),
        },
        kit,
    ))
    .bind_rows()
}

/// Prepared state for [`RowsReplay`].
pub(crate) struct RowsState<U> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Keep the backing cache alive as long as its row reader.
    _cache_dir: TempDir,
    /// Row reader with the selected instrumented graph.
    service: U,
}

/// Replay case for `RowsUseCase::rows` across all four corpora.
pub(crate) struct RowsReplay;

impl<I, U, Bind> ReplayCase<RecordingKit, (I, Bind)> for RowsReplay
where
    I: Instruments,
    U: RowsUseCase + 'static,
    Bind: FnOnce(&Path, &Path, I) -> U,
{
    const OPERATION: OperationId = OperationId::new("query.rows");
    type Prepared = RowsState<U>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (I, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.rows\t")?;
        let repo_dir = memory::materialize_corpus(&fixture)?;
        let cache_dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
        let service = bind(repo_dir.path(), cache_dir.path(), kit);
        Ok(Preparation {
            prepared: RowsState {
                fixture,
                repo_dir,
                _cache_dir: cache_dir,
                service,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let queries: Vec<_> = state
            .fixture
            .rules
            .iter()
            .filter(|spec| !spec.query.contains("???"))
            .map(|spec| memory::make_query(&spec.query))
            .collect();
        let report = state
            .service
            .rows(RunRequest {
                root: state.repo_dir.path().to_path_buf(),
                queries,
                limit: RowLimit::from(2_usize),
            })
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let columns = report
            .columns
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>();
        let cells = report
            .rows
            .iter()
            .map(|row| format!("{:?}", row.cells))
            .collect::<Vec<_>>();
        Ok(vec![format!(
            "query.rows\tcolumns={columns:?}\ttotal={}\tshown={}\tunread={}\tcells={}",
            usize::from(report.total),
            usize::from(report.shown),
            report.unread.len(),
            cells.join("|")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.rows summary", expected, &rows),
            Err(err) => checks.check("query.rows summary", Err(err)),
        }
    }
}

/// Measure `RowsUseCase::rows` cold execution growth at `size` files on disk (using `discard_cache`
/// so every benchmark iteration executes the full pipeline rather than hitting a warm cache).
pub(crate) fn rows_growth(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
    for ix in 0..usize::from(size) {
        let path = dir.path().join(format!("mod_{ix:04}.txt"));
        std::fs::write(path, format!("line_a_{ix}\nline_b_{ix}\n"))
            .map_err(|err| ReplayError::new(err.to_string()))?;
    }
    let root_str = dir.path().to_string_lossy().into_owned();
    let conn = CheckSessionLineConnection::new();
    let uc = ryo_query::factory::new((
        RowsPorts::<ReplayRowsEnv<_, _, _, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: pipeline::replay_cross_file(
                ryo_engine::factory::new(InnerOff).budget(),
                InnerOff,
                ryo_symbols::factory::new(InnerOff),
                ryo_language::testing::trees::factory::new(InnerOff),
            ),
            language: LanguagePortService::new(Languages::default(), InnerOff),
            load: load_factory::programs(ReplayProgramsLoad, InnerOff),
            corpus: corpus_factory::ignore(
                RootPath::from(root_str),
                Vec::new(),
                SkippedDirectories::default(),
                InnerOff,
            ),
            path_globs: path_globs_factory::globset(InnerOff),
            cache: cache_factory::discard(InnerOff),
            session_report: session_report_factory::check_session_line(conn, InnerOff),
            refusal: refusal_factory::unspanned(InnerOff),
            scheduler: scheduler_factory::sequential(InnerOff),
            memory: memory_factory::sysinfo(
                MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(9999_u16)),
                InnerOff,
            ),
            headings: query_headings_factory::empty(InnerOff),
        },
        InnerOff,
    ))
    .bind_rows();
    let request = RunRequest {
        root: dir.path().to_path_buf(),
        queries: vec![memory::make_query("filesystem.line-count")],
        limit: RowLimit::from(usize::from(size)),
    };
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| uc.rows(req).map_or(0, |report| report.rows.len()));
    Ok(())
}
