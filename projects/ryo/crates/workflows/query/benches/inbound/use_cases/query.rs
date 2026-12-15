//! Replay the `query` inbound use case across all four corpora and measure paired N/4N growth.
use crate::application::pipeline;
use crate::application::pipeline::{ReplayProgramsLoad, ReplayProjector, ReplayScan};
use crate::fake_store::Store;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::{CorpusFixture, InnerOff};
use crate::query_fixture::QueryScenario;
use divan::Bencher;
use instrumentation::Instruments;
use ryo_engine::CrossFileServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_language::{
    Dictionaries, FilePath, GivenProjectInventory, LanguagePortService, Languages,
    ProjectSearchScope, RootPath, SymbolTableService,
};
use ryo_plan::lower::types::{RuleId, WrittenText};
use ryo_query::RequestHosts;
use ryo_query::application::pipeline::types::{
    CaseSource, Corpus, CorpusQueryRequest, QueryReport,
};
use ryo_query::domain::admit::types::SourceLanguage;
use ryo_query::domain::route::types::SourceText;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::{QueryFactoryServicePort as _, QueryUseCase};
use ryo_query::inbound::use_cases::query::types::{PipelineEnv, PipelineParts};
use ryo_query::outbound::cache::factory as cache_factory;
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{BuildIdentity, CacheBuild, CacheDirectory, CacheLocation};
use ryo_query::outbound::corpus::factory as corpus_factory;
use ryo_query::outbound::corpus::interface::CorpusOutboundPort;
use ryo_query::outbound::corpus::types::{
    ClosedInventory, FileExecutable, ProjectAuthorityInputs, RepositorySource, SkippedDirectories,
};
use ryo_query::outbound::load::factory as load_factory;
use ryo_query::outbound::load::interface::LoadOutboundPort;
use ryo_query::outbound::path_globs::factory as path_globs_factory;
use ryo_query::outbound::path_globs::interface::PathGlobsOutboundPort;
use ryo_query::outbound::refusal::factory as refusal_factory;
use ryo_query::outbound::refusal::interface::RefusalOutboundPort;
use ryo_query::outbound::scheduler::factory as scheduler_factory;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::factory::CheckSessionLineConnection;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;
use ryo_relations::description::types::LanguageName;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

/// Base input count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
pub(crate) const BASE_INPUTS: u16 = 64;

/// Grouped phantom marker for [`ReplayQueryEnv`].
type QueryEnvMarker<L, C, G, K, R, F, S, I> =
    PhantomData<(fn() -> (L, C, G, K), fn() -> (R, F, S, I))>;

/// Concrete `PipelineEnv` over replay doubles and real adapters.
pub(crate) struct ReplayQueryEnv<Coordinator, D, L, C, G, K, R, F, S, I>(
    QueryEnvMarker<L, C, G, K, R, F, S, I>,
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
    I,
> PipelineEnv for ReplayQueryEnv<Coordinator, D, L, C, G, K, R, F, S, I>
where
    L: LoadOutboundPort + 'static,
    C: CorpusOutboundPort + 'static,
    G: PathGlobsOutboundPort + 'static,
    K: CacheOutboundPort + 'static,
    R: SessionReportOutboundPort + 'static,
    F: RefusalOutboundPort + 'static,
    S: SchedulerOutboundPort + 'static,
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
    type Instruments = I;
}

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
    /// Typed query service with its prepared operator graph.
    service: U,
    /// Count only scans made by this pass.
    calls: Arc<AtomicUsize>,
}

/// Use the selected recorder for the operators, the syntax lookup and the workflow.
pub(crate) fn bind_query(
    repo_dir: &TempDir,
    cache_dir: &TempDir,
    kit: RecordingKit,
    build_id: &'static str,
) -> QueryPass<impl QueryUseCase + use<>> {
    let scan = ReplayScan::default();
    let calls = Arc::clone(&scan.calls);
    let dictionaries = ryo_symbols::factory::new(kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let root_str = repo_dir.path().to_string_lossy().into_owned();
    let conn = CheckSessionLineConnection::new();
    let service = ryo_query::factory::new(PipelineParts::<
        ReplayQueryEnv<_, _, _, _, _, _, _, _, _, _>,
    > {
        scan,
        cross_file: pipeline::replay_cross_file(
            ryo_engine::factory::new(kit.clone()).budget(),
            kit.clone(),
            dictionaries,
            trees,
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
                directory: CacheDirectory::from(cache_dir.path().to_path_buf()),
                build: CacheBuild::Explicit(BuildIdentity::from(build_id)),
            },
            kit.clone(),
        ),
        session_report: session_report_factory::check_session_line(conn, kit.clone()),
        refusal: refusal_factory::unspanned(kit.clone()),
        scheduler: scheduler_factory::sequential(kit.clone()),
        instruments: kit,
    })
    .bind_findings();
    QueryPass { service, calls }
}

/// A single request must produce exactly one successful slot.
fn single_report(
    results: Vec<Result<QueryReport, QueryError>>,
) -> Result<QueryReport, ReplayError> {
    let [result] = <[_; 1]>::try_from(results)
        .map_err(|_results| ReplayError::new("expected one query result"))?;
    result.map_err(|err| ReplayError::new(err.to_string()))
}

impl<U: QueryUseCase> QueryPair<U> {
    /// Runs the `warm_cache` replay scenario (cold + warm hit skipping scans).
    fn warm_cache(&self, fixture: &CorpusFixture, root: &Path) -> Result<Vec<String>, ReplayError> {
        let mut out = Vec::new();

        let req = memory::build_request(fixture, root, SourceLanguage::Recognized)?;
        let cold_report = single_report(self.first.service.query(vec![req.clone()]))?;
        out.push(memory::format_report("query.query", "cold", &cold_report)?);
        out.push(format!(
            "query.query\tcold_scans={}",
            self.first.calls.load(Ordering::Relaxed)
        ));

        let warm_report = single_report(self.second.service.query(vec![req]))?;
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

        let req = memory::build_request(fixture, root, SourceLanguage::Recognized)?;
        let cold_report = single_report(self.first.service.query(vec![req.clone()]))?;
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

        let after_report = single_report(self.second.service.query(vec![req]))?;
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
        let mut out = Vec::new();

        let req_broken = memory::build_request(fixture, root, SourceLanguage::Recognized)?;
        let req_unknown = memory::build_request(
            fixture,
            root,
            SourceLanguage::Named(LanguageName::from("unknown_lang".to_owned())),
        )?;
        for (ix, res) in self
            .service
            .query(vec![req_broken, req_unknown])
            .into_iter()
            .enumerate()
        {
            match res {
                Ok(report) => {
                    out.push(memory::format_report(
                        "query.query",
                        &format!("slot{ix}"),
                        &report,
                    )?);
                }
                Err(QueryError::Unrunnable { id, reason }) => {
                    out.push(format!(
                        "query.query\tslot{ix}=err:unrunnable:{id}:{reason}"
                    ));
                }
                Err(QueryError::SourceLanguage { name }) => {
                    out.push(format!(
                        "query.query\tslot{ix}=err:unknown_language:{}",
                        name.as_ref()
                    ));
                }
                Err(other) => out.push(format!("query.query\tslot{ix}=err:{other}")),
            }
        }
        Ok(out)
    }

    /// Runs the `cross_file_globs` replay scenario.
    fn cross_file_globs(
        &self,
        fixture: &CorpusFixture,
        root: &Path,
    ) -> Result<Vec<String>, ReplayError> {
        let req = memory::build_request(fixture, root, SourceLanguage::Recognized)?;
        let report = single_report(self.service.query(vec![req]))?;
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
        // Both callers read the corpus and cache only at query time, so the
        // second observes the first write and any intervening source edit.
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

/// Measure `QueryUseCase::query` cold execution growth at `size` in-memory corpus files.
pub(crate) fn query_growth(bencher: Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let given: Vec<CaseSource> = (0..usize::from(size))
        .map(|ix| CaseSource {
            executable: FileExecutable::PosixNotExecutable,
            path: FilePath::from(format!("src/mod_{ix:04}.txt")),
            text: SourceText::from(format!("line_a_{ix}\nline_b_{ix}\n")),
        })
        .collect();
    let mut rules = BTreeMap::new();
    let id = RuleId::try_from(WrittenText::from("growth_rule".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let _prev = rules.insert(id, memory::make_named_query("filesystem.line-count"));
    let request = CorpusQueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: PathBuf::from("growth"),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(given),
        beside: Vec::new(),
    };
    let uc = ryo_query::factory::new(
        PipelineParts::<ReplayQueryEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: pipeline::replay_cross_file(
                ryo_engine::factory::new(InnerOff).budget(),
                InnerOff,
                ryo_symbols::factory::new(InnerOff),
                ryo_language::testing::trees::factory::new(InnerOff),
            ),
            language: LanguagePortService::new(Languages::default(), InnerOff),
            load: load_factory::programs(ReplayProgramsLoad, InnerOff),
            corpus: corpus_factory::memory(Vec::new(), GivenProjectInventory::default(), InnerOff),
            path_globs: path_globs_factory::globset(InnerOff),
            cache: cache_factory::discard(InnerOff),
            session_report: session_report_factory::off(InnerOff),
            refusal: refusal_factory::unspanned(InnerOff),
            scheduler: scheduler_factory::sequential(InnerOff),
            instruments: InnerOff,
        },
    )
    .bind_findings();
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| {
            let answers = uc.query(vec![req]);
            answers.iter().filter(|res| res.is_ok()).count()
        });
    Ok(())
}
