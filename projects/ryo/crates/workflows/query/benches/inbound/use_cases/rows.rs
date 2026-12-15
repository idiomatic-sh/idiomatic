//! Replay the `rows` inbound use case across all four corpora and measure paired N/4N growth.

use crate::application::pipeline::{
    ReplayCrossFile, ReplayProgramsLoad, ReplayScan, replay_cross_file,
};
use crate::outbound::corpus::memory::{
    CorpusFixture, InnerOff, expected_lines, load_corpus, make_query, matches_rows,
    materialize_corpus,
};
use instrumentation::Instruments;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_language::RootPath;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_query::RunRequest;
use ryo_query::domain::decode::types::RowLimit;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::inbound::use_cases::rows::types::RowsEnv;
use ryo_query::inbound::use_cases::rows::types::RowsPorts;
use ryo_query::outbound::cache::factory::{discard as discard_cache, file as file_cache};
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{BuildIdentity, CacheBuild, CacheDirectory, CacheLocation};
use ryo_query::outbound::corpus::factory::ignore as ignore_corpus;
use ryo_query::outbound::corpus::interface::CorpusOutboundPort;
use ryo_query::outbound::corpus::types::SkippedDirectories;
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::load::interface::LoadOutboundPort;
use ryo_query::outbound::memory::factory::sysinfo as sysinfo_memory;
use ryo_query::outbound::memory::interface::MemoryOutboundPort;
use ryo_query::outbound::memory::types::{BudgetBasisPoints, MemoryBudget};
use ryo_query::outbound::path_globs::factory::globset as globset_globs;
use ryo_query::outbound::path_globs::interface::PathGlobsOutboundPort;
use ryo_query::outbound::query_headings::factory::empty as empty_headings;
use ryo_query::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use ryo_query::outbound::refusal::factory::unspanned as unspanned_refusal;
use ryo_query::outbound::refusal::interface::RefusalOutboundPort;
use ryo_query::outbound::scheduler::factory::sequential as sequential_scheduler;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort;
use ryo_query::outbound::session_report::factory::{
    CheckSessionLineConnection, check_session_line,
};
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;

use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::marker::PhantomData;
use std::path::Path;
use tempfile::TempDir;

/// Grouped phantom marker for [`ReplayRowsEnv`].
type RowsEnvMarker<L, C, G, K, R, F, S, M, H, I> =
    PhantomData<(fn() -> (L, C, G, K, R), fn() -> (F, S, M, H, I))>;

/// Concrete `RowsEnv` over replay doubles and real adapters.
struct ReplayRowsEnv<Prefix, B, Trees, D, L, C, G, K, R, F, S, M, H, I>(
    RowsEnvMarker<L, C, G, K, R, F, S, M, H, I>,
    PhantomData<(Prefix, B, Trees, D)>,
);

impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: ryo_language::FileTrees,
    D: ryo_language::Dictionaries<Instruments = I>,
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
> RowsEnv for ReplayRowsEnv<Prefix, B, Trees, D, L, C, G, K, R, F, S, M, H, I>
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
    type Scan = ReplayScan<Trees, I, D>;
    type CrossFile = ReplayCrossFile<Prefix, B, Trees, I, D>;
    type Language = ryo_language::LanguagePortService<I>;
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

/// Builds a `RowsUseCase` over `root` for `RowsReplay` and `rows_growth`.
fn make_rows_use_case<I>(
    root: &Path,
    cache_dir: &Path,
    kit: I,
) -> impl ryo_query::inbound::use_cases::rows::interface::RowsUseCase
where
    I: Instruments + 'static,
{
    let root_str = root.to_string_lossy().into_owned();
    let conn = CheckSessionLineConnection::new();
    ryo_query::factory::new((
        RowsPorts::<ReplayRowsEnv<_, _, _, _, _, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: replay_cross_file(
                ryo_engine::factory::new(kit.clone()),
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: ryo_language::LanguagePortService::new(
                ryo_language::Languages::default(),
                kit.clone(),
            ),
            load: programs_load(ReplayProgramsLoad, kit.clone()),
            corpus: ignore_corpus(
                RootPath::from(root_str),
                Vec::new(),
                SkippedDirectories::default(),
                kit.clone(),
            ),
            path_globs: globset_globs(kit.clone()),
            cache: file_cache(
                CacheLocation {
                    directory: CacheDirectory::from(cache_dir.to_path_buf()),
                    build: CacheBuild::Explicit(BuildIdentity::from("replay-rows")),
                },
                kit.clone(),
            ),
            session_report: check_session_line(conn, kit.clone()),
            refusal: unspanned_refusal(kit.clone()),
            scheduler: sequential_scheduler(kit.clone()),
            memory: sysinfo_memory(
                MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(9999_u16)),
                kit.clone(),
            ),
            headings: empty_headings(kit.clone()),
        },
        kit,
    ))
    .bind_rows()
}

/// Prepared state for [`RowsReplay`].
pub(crate) struct RowsState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Temporary cache directory.
    cache_dir: TempDir,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `RowsUseCase::rows` across all four corpora.
pub(crate) struct RowsReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for RowsReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.rows");
    type Prepared = RowsState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.rows\t")?;
        let repo_dir = materialize_corpus(&fixture)?;
        let cache_dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: RowsState {
                fixture,
                repo_dir,
                cache_dir,
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let uc = make_rows_use_case(
            state.repo_dir.path(),
            state.cache_dir.path(),
            state.kit.clone(),
        );
        let queries: Vec<_> = state
            .fixture
            .rules
            .iter()
            .filter(|spec| !spec.query.contains("???"))
            .map(|spec| make_query(&spec.query))
            .collect();
        let report = uc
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
            Ok(rows) => matches_rows(checks, "query.rows summary", expected, &rows),
            Err(err) => checks.check("query.rows summary", Err(err)),
        }
    }
}

/// Select one production phase of the same captured run and verify its finished table.
pub(crate) struct RowsPhaseReplay<const REPORT: bool>;

impl<const REPORT: bool> ReplayCase<RecordingKit> for RowsPhaseReplay<REPORT> {
    const OPERATION: OperationId = OperationId::new(if REPORT {
        "query.rows.report"
    } else {
        "query.rows.request"
    });
    type Prepared = RowsState<ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Result<Vec<String>, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        RowsReplay::prepare(capture, kit.at_point(Self::OPERATION.into()))
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        RowsReplay::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        RowsReplay::<ComponentKit>::verify(expected, actual, checks);
    }
}

/// Measure `RowsUseCase::rows` cold execution growth at `size` files on disk (using `discard_cache`
/// so every benchmark iteration executes the full pipeline rather than hitting a warm cache).
pub(crate) fn rows_growth(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
    for ix in 0..usize::from(size) {
        let path = dir.path().join(format!("mod_{ix:04}.txt"));
        std::fs::write(path, format!("line_a_{ix}\nline_b_{ix}\n"))
            .map_err(|err| ReplayError::new(err.to_string()))?;
    }
    let root_str = dir.path().to_string_lossy().into_owned();
    let conn = CheckSessionLineConnection::new();
    let uc = ryo_query::factory::new((
        RowsPorts::<ReplayRowsEnv<_, _, _, _, _, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: replay_cross_file(
                ryo_engine::factory::new(InnerOff),
                InnerOff,
                ryo_symbols::factory::new(InnerOff),
                ryo_language::testing::trees::factory::new(InnerOff),
            ),
            language: ryo_language::LanguagePortService::new(
                ryo_language::Languages::default(),
                InnerOff,
            ),
            load: programs_load(ReplayProgramsLoad, InnerOff),
            corpus: ignore_corpus(
                RootPath::from(root_str),
                Vec::new(),
                SkippedDirectories::default(),
                InnerOff,
            ),
            path_globs: globset_globs(InnerOff),
            cache: discard_cache(InnerOff),
            session_report: check_session_line(conn, InnerOff),
            refusal: unspanned_refusal(InnerOff),
            scheduler: sequential_scheduler(InnerOff),
            memory: sysinfo_memory(
                MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(9999_u16)),
                InnerOff,
            ),
            headings: empty_headings(InnerOff),
        },
        InnerOff,
    ))
    .bind_rows();
    let request = RunRequest {
        root: dir.path().to_path_buf(),
        queries: vec![make_query("filesystem.line-count")],
        limit: RowLimit::from(usize::from(size)),
    };
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| uc.rows(req).map_or(0, |report| report.rows.len()));
    Ok(())
}
