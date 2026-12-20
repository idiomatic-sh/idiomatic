//! Replay the `cache/file` outbound adapter across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Off;
use ryo_language::author::types::{FilePath, GivenProjectInventory};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, CorpusSelection, ExecutableMode, InlineSource,
    QueryBuildIdentity, QueryBuildTag, QueryCacheKeepOutcome, QueryCachePersistence, QueryConfig,
    QueryCorpus, QueryReport, QuerySourceBody, SchedulerSelection, SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tempfile::TempDir;

/// Prepared state for [`FileReplay`].
pub(crate) struct FileState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Temporary cache root directory.
    cache_dir: TempDir,
    /// Component-selected kit observing `cache.keep`.
    kit: ComponentKit,
}

/// Replay case for the `cache/file` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct FileReplay;

impl ReplayCase<RecordingKit> for FileReplay {
    const OPERATION: OperationId = OperationId::new("query.cache.file");
    type Prepared = FileState;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.cache.file\t")?;
        let cache_dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: FileState {
                fixture,
                cache_dir,
                kit: kit.at_point("cache.keep"),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let config = QueryConfig {
            cache: CacheSelection::FileExplicit {
                directory: state.cache_dir.path().to_path_buf(),
                build: QueryBuildTag("replay-file-cache".to_owned()),
            },
            corpus: CorpusSelection::Memory {
                files: memory::memory_corpus_files(&state.fixture),
                inventory: GivenProjectInventory::default(),
            },
            scheduler: SchedulerSelection::Sequential,
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (cold_uc, cold_scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config.clone(),
            None,
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("cache_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, memory::make_query_rule("filesystem.line-count")?);
        let requests: Vec<BatchQueryRequest> = state
            .fixture
            .files
            .iter()
            .map(|file| {
                let mut req = memory::walked_request(PathBuf::from("file-cache"), rules.clone());
                let body = String::from_utf8_lossy(&file.bytes()).into_owned();
                req.corpus = QueryCorpus::Given(vec![InlineSource {
                    path: FilePath::from(file.path.clone()),
                    source: QuerySourceBody(body),
                    permission: ExecutableMode::PosixNotExecutable,
                }]);
                req
            })
            .collect();
        let cold_reports: Vec<QueryReport> = cold_uc
            .query_batch(
                ryo_query::inbound::use_cases::query::types::BatchQueryRequests(requests.clone()),
            )
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let (warm_uc, warm_scans) =
            fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, Off);
        let warm_reports: Vec<QueryReport> = warm_uc
            .query_batch(ryo_query::inbound::use_cases::query::types::BatchQueryRequests(requests))
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let scope_count = cold_reports.len();
        let build_id = warm_uc
            .cache_build_identity()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let snapshot = warm_uc
            .cache_read()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let keep_outcome = warm_uc
            .cache_keep(
                ryo_query::inbound::use_cases::query::types::QueryKeptScopes(
                    snapshot.scopes.clone(),
                ),
            )
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let answers_equal = cold_reports.len() == warm_reports.len()
            && cold_reports.iter().zip(&warm_reports).all(|(cold, warm)| {
                cold.rows == warm.rows
                    && cold.unread == warm.unread
                    && cold.unknowns == warm.unknowns
                    && cold.skipped == warm.skipped
            });
        let exact_match = answers_equal
            && build_id
                == QueryBuildIdentity::Tagged(QueryBuildTag("replay-file-cache".to_owned()))
            && snapshot.persistence == QueryCachePersistence::Active
            && snapshot.scopes.len() == scope_count
            && keep_outcome == QueryCacheKeepOutcome::Kept
            && cold_scans.load(Ordering::SeqCst) == state.fixture.files.len()
            && warm_scans.load(Ordering::SeqCst) == 0_usize
            && state.cache_dir.path().join("findings.bin").exists();
        let total_bytes: usize = state
            .fixture
            .files
            .iter()
            .map(|file| file.bytes().len())
            .sum();
        Ok(vec![format!(
            "query.cache.file\tscopes={scope_count}\tbytes={total_bytes}\tmatch={exact_match}"
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.cache.file summary", expected, &rows),
            Err(err) => checks.check("query.cache.file summary", Err(err)),
        }
    }
}
