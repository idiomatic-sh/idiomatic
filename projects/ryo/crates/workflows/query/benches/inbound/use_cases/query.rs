//! Replay the unified `query` inbound use case (`query` + `rows`) across all four corpora and
//! measure paired N/4N growth.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::{CorpusFixture, InnerOff};
use crate::query_fixture::QueryScenario;
use divan::Bencher;
use instrumentation::Instruments;
use ryo_language::author::types::{FilePath, RootPath};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, ExecutableMode, InlineSource, MaxRows, MemorySelection,
    QueryBasisPoints, QueryBuildTag, QueryConfig, QueryCorpus, QueryLanguage, QueryReport,
    QuerySourceBody, RunRequest, SchedulerSelection, SessionReportSelection,
};
use ryo_relations::description::types::LanguageName;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_table::table::types::ColumnName;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

/// Base input count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
pub(crate) const BASE_INPUTS: u16 = 64;

/// Prepared state for [`QueryReplay`].
pub(crate) struct QueryState<U> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Keep both observations on one on-disk cache for the entire sample.
    _cache_dir: TempDir,
    /// Scenario selected once from the capture mode.
    scenario: QueryScenario<QueryPass<U>, QueryPair<U>>,
}

/// Independent callers sharing the repository and cache directory.
struct QueryPair<U> {
    /// First request and its independent scan count.
    first: QueryPass<U>,
    /// Fresh caller over the same files for cache reuse and invalidation.
    second: QueryPass<U>,
}

/// Replay case for `QueryUseCase::query` across all four corpora.
pub(crate) struct QueryReplay;

/// An independently bound use case and the counter of its scan adapter.
pub(crate) struct QueryPass<U> {
    /// Typed query use case with its prepared operator graph.
    service: U,
    /// Count only scans made by this pass.
    calls: Arc<AtomicUsize>,
}

/// Bind a complete [`QueryUseCase`] for findings execution via `ryo_query::factory::new`.
pub(crate) fn bind_query(
    repo_dir: &TempDir,
    cache_dir: &TempDir,
    kit: RecordingKit,
    build_id: &'static str,
) -> QueryPass<impl QueryUseCase + use<>> {
    let root_str = repo_dir.path().to_string_lossy().into_owned();
    let config = QueryConfig {
        cache: CacheSelection::FileExplicit {
            directory: cache_dir.path().to_path_buf(),
            build: QueryBuildTag(build_id.to_owned()),
        },
        corpus: CorpusSelection::Disk {
            root: RootPath::from(root_str),
            beside: Vec::new(),
            skipped_directories: Vec::new(),
        },
        scheduler: SchedulerSelection::Sequential,
        session_report: SessionReportSelection::CheckSessionLine,
        ..QueryConfig::default()
    };
    let (service, calls) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, kit);
    QueryPass { service, calls }
}

/// Bind a complete [`QueryUseCase`] for tabular row execution via `ryo_query::factory::new`.
pub(crate) fn bind_rows<I>(root: &Path, cache_dir: &Path, kit: I) -> impl QueryUseCase + use<I>
where
    I: Instruments + 'static,
{
    let root_str = root.to_string_lossy().into_owned();
    let config = QueryConfig {
        cache: CacheSelection::FileExplicit {
            directory: cache_dir.to_path_buf(),
            build: QueryBuildTag("replay-rows".to_owned()),
        },
        corpus: CorpusSelection::Disk {
            root: RootPath::from(root_str),
            beside: Vec::new(),
            skipped_directories: Vec::new(),
        },
        memory: MemorySelection::SysinfoFractionBps(QueryBasisPoints(9999_u16)),
        scheduler: SchedulerSelection::Sequential,
        session_report: SessionReportSelection::CheckSessionLine,
        ..QueryConfig::default()
    };
    let (service, _calls) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, kit);
    service
}

/// Converts a single-request query result into a [`ReplayError`] on failure.
fn single_report(result: Result<QueryReport, QueryError>) -> Result<QueryReport, ReplayError> {
    result.map_err(|err| ReplayError::new(err.to_string()))
}

/// Classifies one batch slot result into its deterministic refusal oracle line.
fn classify(ix: usize, res: Result<QueryReport, QueryError>) -> Result<String, ReplayError> {
    match res {
        Ok(report) => memory::format_report("query.query", &format!("slot{ix}"), &report),
        Err(QueryError::Unrunnable { id, reason }) => Ok(format!(
            "query.query\tslot{ix}=err:unrunnable:{id}:{reason}"
        )),
        Err(QueryError::SourceLanguage { name }) => Ok(format!(
            "query.query\tslot{ix}=err:unknown_language:{}",
            name.as_ref()
        )),
        Err(other) => Ok(format!("query.query\tslot{ix}=err:{other}")),
    }
}

impl<U: QueryUseCase> QueryPair<U> {
    /// Runs the `warm_cache` replay scenario (cold + warm hit skipping scans).
    fn warm_cache(&self, fixture: &CorpusFixture, root: &Path) -> Result<Vec<String>, ReplayError> {
        let mut out = Vec::new();

        let req = memory::build_request(fixture, root, QueryLanguage::Recognized)?;
        let cold_report = single_report(self.first.service.query(req.clone()))?;
        out.push(memory::format_report("query.query", "cold", &cold_report)?);
        out.push(format!(
            "query.query\tcold_scans={}",
            self.first.calls.load(Ordering::Relaxed)
        ));

        let warm_report = single_report(self.second.service.query(req))?;
        out.push(memory::format_report("query.query", "warm", &warm_report)?);
        out.push(format!(
            "query.query\twarm_scans={}",
            self.second.calls.load(Ordering::Relaxed)
        ));
        Ok(out)
    }

    /// Runs the `edit_invalidation` replay scenario (cold + file edit + re-query).
    fn edit_invalidation(
        &self,
        fixture: &CorpusFixture,
        root: &Path,
    ) -> Result<Vec<String>, ReplayError> {
        let mut out = Vec::new();

        let req = memory::build_request(fixture, root, QueryLanguage::Recognized)?;
        let cold_report = single_report(self.first.service.query(req.clone()))?;
        out.push(memory::format_report(
            "query.query",
            "before_edit",
            &cold_report,
        )?);
        out.push(format!(
            "query.query\tbefore_scans={}",
            self.first.calls.load(Ordering::Relaxed)
        ));

        if let Some((edit_path, new_lines)) = &fixture.edit {
            let full = root.join(edit_path);
            let updated = "edited_line\n".repeat(*new_lines);
            std::fs::write(&full, updated).map_err(|err| ReplayError::new(err.to_string()))?;
        }

        let after_report = single_report(self.second.service.query(req))?;
        out.push(memory::format_report(
            "query.query",
            "after_edit",
            &after_report,
        )?);
        out.push(format!(
            "query.query\tafter_scans={}",
            self.second.calls.load(Ordering::Relaxed)
        ));
        Ok(out)
    }
}

impl<U: QueryUseCase> QueryPass<U> {
    /// Runs the `refusal` replay scenario (unrunnable rule + unknown language).
    fn refusal(&self, fixture: &CorpusFixture, root: &Path) -> Result<Vec<String>, ReplayError> {
        let req_broken = memory::build_request(fixture, root, QueryLanguage::Recognized)?;
        let req_unknown = memory::build_request(
            fixture,
            root,
            QueryLanguage::Named(LanguageName::from("unknown_lang".to_owned())),
        )?;
        let batch = self.service.query_batch_with_tally(
            ryo_query::inbound::use_cases::query::types::BatchQueryRequests(vec![
                req_broken,
                req_unknown,
            ]),
        );
        if batch.round_tally.failed_calls.0 != 2_i64 || batch.round_tally.reasons.is_empty() {
            return Err(ReplayError::new(format!(
                "expected 2 failed calls with refusal reasons in round_tally, observed {:?}",
                batch.round_tally
            )));
        }
        batch
            .results
            .into_iter()
            .enumerate()
            .map(|(ix, res)| classify(ix, res))
            .collect()
    }

    /// Runs the `cross_file_globs` replay scenario.
    fn cross_file_globs(
        &self,
        fixture: &CorpusFixture,
        root: &Path,
    ) -> Result<Vec<String>, ReplayError> {
        let req = memory::build_request(fixture, root, QueryLanguage::Recognized)?;
        let report = single_report(self.service.query(req))?;
        Ok(vec![
            memory::format_report("query.query", "run", &report)?,
            format!("query.query\tscans={}", self.calls.load(Ordering::Relaxed)),
        ])
    }
}

impl<U, Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for QueryReplay
where
    U: QueryUseCase + 'static,
    Bind: Fn(&TempDir, &TempDir, RecordingKit, &'static str) -> QueryPass<U>,
{
    const OPERATION: OperationId = OperationId::new("query.query");
    type Prepared = QueryState<U>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.query\t")?;
        let repo_dir = memory::materialize_corpus(&fixture)?;
        let cache_dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
        let pass = |build| bind(&repo_dir, &cache_dir, kit.clone(), build);
        let pair = |build| QueryPair {
            first: pass(build),
            second: pass(build),
        };
        let scenario = QueryScenario::prepare(&fixture.mode, pass, pair)?;
        Ok(Preparation {
            prepared: QueryState {
                fixture,
                repo_dir,
                _cache_dir: cache_dir,
                scenario,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let fixture = &state.fixture;
        let root = state.repo_dir.path();
        match &state.scenario {
            QueryScenario::WarmCache(pair) => pair.warm_cache(fixture, root),
            QueryScenario::EditInvalidation(pair) => pair.edit_invalidation(fixture, root),
            QueryScenario::Refusal(pass) => pass.refusal(fixture, root),
            QueryScenario::CrossFileGlobs(pass) => pass.cross_file_globs(fixture, root),
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.query rows", expected, &rows),
            Err(err) => checks.check("query.query rows", Err(err)),
        }
    }
}

/// Projects owned `ColumnName` headings into string slices for oracle formatting.
struct RowsColumnsView<'a>(&'a [ColumnName]);

impl<'a> RowsColumnsView<'a> {
    /// Returns the projected column heading names in display order.
    fn columns(&self) -> Vec<&'a str> {
        self.0.iter().map(AsRef::as_ref).collect()
    }
}

/// Prepared state for [`RowsReplay`].
pub(crate) struct RowsState<U> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Keep the backing cache alive as long as its row reader.
    _cache_dir: TempDir,
    /// Unified query use case with the selected instrumented graph.
    service: U,
}

/// Replay case for `QueryUseCase::rows` across all four corpora.
pub(crate) struct RowsReplay;

impl<I, U, Bind> ReplayCase<RecordingKit, (I, Bind)> for RowsReplay
where
    I: Instruments,
    U: QueryUseCase + 'static,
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
        let queries = state
            .fixture
            .rules
            .iter()
            .filter(|spec| !spec.query.contains("???"))
            .map(|spec| memory::make_query(&spec.query))
            .collect::<Result<Vec<_>, _>>()?;
        let report = state
            .service
            .rows(RunRequest {
                root: state.repo_dir.path().to_path_buf(),
                queries,
                limit: MaxRows::from(2_usize),
            })
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let columns = RowsColumnsView(&report.columns).columns();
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

/// One production call of `query.rows.request`.
pub(crate) struct RowsRequestReplay;

impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for RowsRequestReplay
where
    RowsReplay: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
{
    const OPERATION: OperationId = OperationId::new("query.rows.request");
    type Prepared = <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Prepared;
    type Expected = Vec<String>;
    type Output<'a>
        = <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        RowsReplay::prepare(capture, (kit.at_point("query.rows.request"), bind))
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::verify(
            expected, actual, checks,
        );
    }
}

/// One production call of `query.rows.report`.
pub(crate) struct RowsReportReplay;

impl<Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for RowsReportReplay
where
    RowsReplay: ReplayCase<RecordingKit, (ComponentKit, Bind), Expected = Vec<String>>,
{
    const OPERATION: OperationId = OperationId::new("query.rows.report");
    type Prepared = <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Prepared;
    type Expected = Vec<String>;
    type Output<'a>
        = <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        RowsReplay::prepare(capture, (kit.at_point("query.rows.report"), bind))
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <RowsReplay as ReplayCase<RecordingKit, (ComponentKit, Bind)>>::verify(
            expected, actual, checks,
        );
    }
}

/// Measure `QueryUseCase::query` cold execution growth at `size` in-memory corpus files.
pub(crate) fn query_growth(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let given: Vec<InlineSource> = (0..usize::from(size))
        .map(|ix| InlineSource {
            permission: ExecutableMode::PosixNotExecutable,
            path: FilePath::from(format!("src/mod_{ix:04}.txt")),
            source: QuerySourceBody(format!("line_a_{ix}\nline_b_{ix}\n")),
        })
        .collect();
    let mut rules = BTreeMap::new();
    let id = RuleId::try_from(WrittenText::from("growth_rule".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let _prev = rules.insert(id, memory::make_query_rule("filesystem.line-count")?);
    let mut request = memory::walked_request(PathBuf::from("growth"), rules);
    request.corpus = QueryCorpus::Given(given);
    let config = QueryConfig {
        cache: CacheSelection::Discard,
        scheduler: SchedulerSelection::Sequential,
        session_report: SessionReportSelection::Off,
        ..QueryConfig::default()
    };
    let (uc, _calls) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, InnerOff);
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| usize::from(uc.query(req).is_ok()));
    Ok(())
}

/// Measure `QueryUseCase::rows` cold execution growth at `size` files on disk (using
/// `CacheSelection::Discard` so every benchmark iteration executes the full pipeline).
pub(crate) fn rows_growth(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
    for ix in 0..usize::from(size) {
        let path = dir.path().join(format!("mod_{ix:04}.txt"));
        std::fs::write(path, format!("line_a_{ix}\nline_b_{ix}\n"))
            .map_err(|err| ReplayError::new(err.to_string()))?;
    }
    let root_str = dir.path().to_string_lossy().into_owned();
    let config = QueryConfig {
        cache: CacheSelection::Discard,
        corpus: CorpusSelection::Disk {
            root: RootPath::from(root_str),
            beside: Vec::new(),
            skipped_directories: Vec::new(),
        },
        memory: MemorySelection::SysinfoFractionBps(QueryBasisPoints(9999_u16)),
        scheduler: SchedulerSelection::Sequential,
        session_report: SessionReportSelection::CheckSessionLine,
        ..QueryConfig::default()
    };
    let (uc, _calls) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, InnerOff);
    let request = RunRequest {
        root: dir.path().to_path_buf(),
        queries: vec![memory::make_query("filesystem.line-count")?],
        limit: MaxRows::from(usize::from(size)),
    };
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| uc.rows(req).map_or(0_usize, |report| report.rows.len()));
    Ok(())
}
