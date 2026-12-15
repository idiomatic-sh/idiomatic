//! Replay the `query` inbound use case across all four corpora and measure paired N/4N growth.

use instrumentation::Instruments;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_language::{FilePath, GivenProjectInventory, ProjectSearchScope, RootPath};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_plan::lower::types::{RuleId, WrittenText};
use ryo_query::application::pipeline::types::{
    CaseSource, Corpus, CorpusQueryRequest, QueryReport,
};
use ryo_query::domain::admit::types::SourceLanguage;
use ryo_query::domain::route::types::SourceText;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::PipelineEnv;
use ryo_query::inbound::use_cases::query::types::PipelineParts;
use ryo_query::outbound::cache::factory::{discard as discard_cache, file as file_cache};
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{BuildIdentity, CacheBuild, CacheDirectory, CacheLocation};
use ryo_query::outbound::corpus::factory::{ignore as ignore_corpus, memory as memory_corpus};
use ryo_query::outbound::corpus::interface::CorpusOutboundPort;
use ryo_query::outbound::corpus::types::{
    ClosedInventory, FileExecutable, ProjectAuthorityInputs, RepositorySource, SkippedDirectories,
};
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::load::interface::LoadOutboundPort;
use ryo_query::outbound::path_globs::factory::globset as globset_globs;
use ryo_query::outbound::path_globs::interface::PathGlobsOutboundPort;
use ryo_query::outbound::refusal::factory::unspanned as unspanned_refusal;
use ryo_query::outbound::refusal::interface::RefusalOutboundPort;
use ryo_query::outbound::scheduler::factory::sequential as sequential_scheduler;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort;
use ryo_query::outbound::session_report::factory::{
    CheckSessionLineConnection, check_session_line, off as off_report,
};
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;

use ryo_relations::description::types::LanguageName;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tempfile::TempDir;

/// Base input count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
pub(crate) const BASE_INPUTS: u16 = 64;

use crate::application::pipeline::{
    ReplayCrossFile, ReplayProgramsLoad, ReplayScan, replay_cross_file,
};
use crate::outbound::corpus::memory::{
    CorpusFixture, InnerOff, build_request, expected_lines, format_report, load_corpus,
    make_named_query, matches_rows, materialize_corpus,
};

/// Grouped phantom marker for [`ReplayQueryEnv`].
type QueryEnvMarker<L, C, G, K, R, F, S, I> =
    PhantomData<(fn() -> (L, C, G, K), fn() -> (R, F, S, I))>;

/// Concrete `PipelineEnv` over replay doubles and real adapters.
pub(crate) struct ReplayQueryEnv<Prefix, B, Trees, D, L, C, G, K, R, F, S, I>(
    QueryEnvMarker<L, C, G, K, R, F, S, I>,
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
    I,
> PipelineEnv for ReplayQueryEnv<Prefix, B, Trees, D, L, C, G, K, R, F, S, I>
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
    scenario: QueryScenario<U>,
}

/// Each scenario owns exactly the callers it needs.
enum QueryScenario<U> {
    /// Reuse the on-disk cache with an independent caller.
    WarmCache(QueryPair<U>),
    /// Re-query after changing a source file.
    EditInvalidation(QueryPair<U>),
    /// Observe both rejected slots in one batch.
    Refusal(QueryPass<U>),
    /// Apply path globs to the cross-file query.
    CrossFileGlobs(QueryPass<U>),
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
        ReplayQueryEnv<_, _, _, _, _, _, _, _, _, _, _, _>,
    > {
        scan,
        cross_file: replay_cross_file(
            ryo_engine::factory::new(kit.clone()),
            kit.clone(),
            dictionaries,
            trees,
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
                directory: CacheDirectory::from(cache_dir.path().to_path_buf()),
                build: CacheBuild::Explicit(BuildIdentity::from(build_id)),
            },
            kit.clone(),
        ),
        session_report: check_session_line(conn, kit.clone()),
        refusal: unspanned_refusal(kit.clone()),
        scheduler: sequential_scheduler(kit.clone()),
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

        let req = build_request(fixture, root, SourceLanguage::Recognized)?;
        let cold_report = single_report(self.first.service.query(vec![req.clone()]))?;
        out.push(format_report("query.query", "cold", &cold_report)?);
        out.push(format!(
            "query.query\tcold_scans={}",
            self.first.calls.load(Ordering::Relaxed)
        ));

        let warm_report = single_report(self.second.service.query(vec![req]))?;
        out.push(format_report("query.query", "warm", &warm_report)?);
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

        let req = build_request(fixture, root, SourceLanguage::Recognized)?;
        let cold_report = single_report(self.first.service.query(vec![req.clone()]))?;
        out.push(format_report("query.query", "before_edit", &cold_report)?);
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
        out.push(format_report("query.query", "after_edit", &after_report)?);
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

        let req_broken = build_request(fixture, root, SourceLanguage::Recognized)?;
        let req_unknown = build_request(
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
                    out.push(format_report("query.query", &format!("slot{ix}"), &report)?);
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
        let req = build_request(fixture, root, SourceLanguage::Recognized)?;
        let report = single_report(self.service.query(vec![req]))?;
        Ok(vec![
            format_report("query.query", "run", &report)?,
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
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.query\t")?;
        let repo_dir = materialize_corpus(&fixture)?;
        let cache_dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
        let pass = |build| bind(&repo_dir, &cache_dir, kit.clone(), build);
        // Both callers read the corpus and cache only at query time, so the
        // second observes the first write and any intervening source edit.
        let pair = |build| QueryPair {
            first: pass(build),
            second: pass(build),
        };
        let scenario = match fixture.mode.as_str() {
            "warm_cache" => QueryScenario::WarmCache(pair("replay-warm")),
            "edit_invalidation" => QueryScenario::EditInvalidation(pair("replay-edit")),
            "refusal" => QueryScenario::Refusal(pass("replay-refusal")),
            "cross_file_globs" => QueryScenario::CrossFileGlobs(pass("replay-cross")),
            mode => {
                return Err(ReplayError::new(format!(
                    "unknown query replay mode {mode:?}"
                )));
            }
        };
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
            Ok(rows) => matches_rows(checks, "query.query rows", expected, &rows),
            Err(err) => checks.check("query.query rows", Err(err)),
        }
    }
}

/// Measure `QueryUseCase::query` cold execution growth at `size` in-memory corpus files.
pub(crate) fn query_growth(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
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
    let _prev = rules.insert(id, make_named_query("filesystem.line-count"));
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
    let uc = ryo_query::factory::new(PipelineParts::<
        ReplayQueryEnv<_, _, _, _, _, _, _, _, _, _, _, _>,
    > {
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
        corpus: memory_corpus(Vec::new(), GivenProjectInventory::default(), InnerOff),
        path_globs: globset_globs(InnerOff),
        cache: discard_cache(InnerOff),
        session_report: off_report(InnerOff),
        refusal: unspanned_refusal(InnerOff),
        scheduler: sequential_scheduler(InnerOff),
        instruments: InnerOff,
    })
    .bind_findings();
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| {
            let answers = uc.query(vec![req]);
            answers.iter().filter(|res| res.is_ok()).count()
        });
    Ok(())
}
