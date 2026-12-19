//! Replay the `pipeline` application service across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::{CorpusFixture, format_report};
use instrumentation::Instruments;
use ryo_language::author::types::{GivenProjectInventory, RootPath};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, QueryBuildTag, QueryConfig, QueryLanguage, SchedulerSelection,
    SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::path::Path;
use tempfile::TempDir;

/// Prepared state for [`PipelineReplay`].
pub(crate) struct PipelineState<U> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Unified query use case bound to this sample's recorder.
    service: U,
}

/// Replay case for the `pipeline` application service executed via `QueryUseCase::query`.
pub(crate) struct PipelineReplay;

/// Construct the file-backed query pipeline over the materialized corpus via `ryo_query::factory::new`.
pub(crate) fn bind_pipeline<I>(root: &Path, kit: I) -> impl QueryUseCase + use<I>
where
    I: Instruments + 'static,
{
    let root_str = root.to_string_lossy().into_owned();
    let config = QueryConfig {
        cache: CacheSelection::Memory,
        corpus: CorpusSelection::Disk {
            root: RootPath::from(root_str),
            beside: Vec::new(),
            skipped_directories: Vec::new(),
        },
        scheduler: SchedulerSelection::Sequential,
        session_report: SessionReportSelection::Off,
        ..QueryConfig::default()
    };
    let (uc, _scans) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, kit);
    uc
}

/// Run one clean query and require the captured row payload, subject, and location.
pub(crate) fn execute_pipeline(
    service: &impl QueryUseCase,
    fixture: &CorpusFixture,
    root: &Path,
) -> Result<Vec<String>, ReplayError> {
    let mut clean_fixture = fixture.clone();
    clean_fixture
        .rules
        .retain(|rule| !rule.query.contains("???"));
    let req = memory::build_request(&clean_fixture, root, QueryLanguage::Recognized)?;
    let report = service
        .query(req)
        .map_err(|err| ReplayError::new(err.to_string()))?;
    Ok(vec![format_report("query.pipeline", "ok", &report)?])
}

impl<I, U, Bind> ReplayCase<RecordingKit, (I, Bind)> for PipelineReplay
where
    I: Instruments,
    U: QueryUseCase + 'static,
    Bind: FnOnce(&Path, I) -> U,
{
    const OPERATION: OperationId = OperationId::new("query.pipeline");
    type Prepared = PipelineState<U>;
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
        let expected = memory::expected_lines(capture, "query.pipeline\t")?;
        let repo_dir = memory::materialize_corpus(&fixture)?;
        let service = bind(repo_dir.path(), kit);
        Ok(Preparation {
            prepared: PipelineState {
                fixture,
                repo_dir,
                service,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_pipeline(&state.service, &state.fixture, state.repo_dir.path())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.pipeline summary", expected, &rows),
            Err(err) => checks.check("query.pipeline summary", Err(err)),
        }
    }
}

/// Bind an in-memory corpus with a file-backed findings cache so `ScopeReplay` can inspect the
/// exact persisted 16-byte scope key in `findings.bin`.
pub(crate) fn bind_scope<I>(
    fixture: &CorpusFixture,
    cache_dir: &Path,
    kit: I,
) -> impl QueryUseCase + use<I>
where
    I: Instruments + 'static,
{
    let config = QueryConfig {
        cache: CacheSelection::FileExplicit {
            directory: cache_dir.to_path_buf(),
            build: QueryBuildTag("replay-scope".to_owned()),
        },
        corpus: CorpusSelection::Memory {
            files: memory::memory_corpus_files(fixture),
            inventory: GivenProjectInventory::default(),
        },
        scheduler: SchedulerSelection::Sequential,
        session_report: SessionReportSelection::Off,
        ..QueryConfig::default()
    };
    let (uc, _scans) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, kit);
    uc
}

/// One production call of `query.query.read` (`application/pipeline/concepts/slot_observer`)
/// executing a single materialized corpus file through the real pipeline and observer service.
pub(crate) struct SlotObserverReplay;

impl<U, Bind> ReplayCase<RecordingKit, (RecordingKit, Bind)> for SlotObserverReplay
where
    U: QueryUseCase + 'static,
    Bind: FnOnce(&Path, ComponentKit) -> U,
{
    const OPERATION: OperationId = OperationId::new("query.query.read");
    type Prepared = PipelineState<U>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut fixture = memory::load_corpus(capture)?;
        fixture.files.truncate(1);
        fixture.rules.truncate(1);
        let first_file = fixture
            .files
            .first()
            .ok_or_else(|| ReplayError::new("corpus fixture requires at least one file"))?;
        let first_rule = fixture
            .rules
            .first()
            .ok_or_else(|| ReplayError::new("corpus fixture requires at least one rule"))?;
        let expected = vec![format!(
            "query.pipeline\tok\trows=1\titems={}:Value(Number({})):1",
            first_rule.id, first_file.lines,
        )];
        let repo_dir = memory::materialize_corpus(&fixture)?;
        let service = bind(repo_dir.path(), kit.at_point("query.query.read"));
        Ok(Preparation {
            prepared: PipelineState {
                fixture,
                repo_dir,
                service,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_pipeline(&state.service, &state.fixture, state.repo_dir.path())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.pipeline summary", expected, &rows),
            Err(err) => checks.check("query.pipeline summary", Err(err)),
        }
    }
}
