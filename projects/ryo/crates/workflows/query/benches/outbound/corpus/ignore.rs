//! Replay the `corpus/ignore` outbound adapter across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::{CorpusRunEvidence, ExpectedCorpus, ExpectedCorpusFile};
use instrumentation::Off;
use ryo_language::author::types::{FilePath, RootPath};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, DiskListing, QueryConfig, QueryCorpus, SchedulerSelection,
    SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use tempfile::TempDir;

/// Disk reader helper loading materialized bytes for corpus verification.
struct DiskReader<'a>(&'a Path);

impl DiskReader<'_> {
    /// Reads raw bytes from a materialized corpus path relative to the fixture root.
    fn read_bytes(&self, relative: &str) -> Result<Vec<u8>, ReplayError> {
        std::fs::read(self.0.join(relative)).map_err(|err| ReplayError::new(err.to_string()))
    }
}

/// Prepared state for [`IgnoreReplay`].
pub(crate) struct IgnoreState {
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Component-selected kit observing `corpus.inventory`.
    kit: ComponentKit,
}

/// Replay case for the `corpus/ignore` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct IgnoreReplay;

impl ReplayCase<RecordingKit> for IgnoreReplay {
    const OPERATION: OperationId = OperationId::new("query.corpus.ignore");
    type Prepared = IgnoreState;
    type Expected = ExpectedCorpus;
    type Output<'a>
        = Result<CorpusRunEvidence, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.corpus.ignore\t")?;
        let repo_dir = memory::materialize_corpus(&fixture)?;
        let mut files = Vec::with_capacity(fixture.files.len());
        let reader = DiskReader(repo_dir.path());
        for file in &fixture.files {
            let disk_bytes = reader.read_bytes(&file.path)?;
            files.push(ExpectedCorpusFile {
                path: file.path.clone(),
                bytes: disk_bytes,
            });
        }
        files.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(Preparation {
            prepared: IgnoreState {
                repo_dir,
                kit: kit.at_point("corpus.inventory"),
            },
            expected: ExpectedCorpus {
                files,
                summary: expected,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let root = RootPath::from(state.repo_dir.path().to_string_lossy().into_owned());
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Disk {
                root,
                beside: Vec::new(),
                skipped_directories: Vec::new(),
            },
            scheduler: SchedulerSelection::Sequential,
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (uc, _scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config.clone(),
            Some(Arc::clone(&observed)),
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("corpus_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, memory::make_query_rule("filesystem.line-count")?);
        let request = memory::walked_request(state.repo_dir.path().to_path_buf(), rules.clone());
        let walked_report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let root_usable = walked_report.unread.is_empty();
        let mut dynamic_config = config;
        dynamic_config.corpus = CorpusSelection::DynamicDisk {
            beside: Vec::new(),
            skipped_directories: Vec::new(),
        };
        let (missing_uc, _missing_scans) =
            fixtures::build_replay_use_case(ReplayProgramsLoad::new(), dynamic_config, None, Off);
        let mut missing_request =
            memory::walked_request(state.repo_dir.path().to_path_buf(), rules);
        missing_request.corpus = QueryCorpus::Disk(DiskListing::Listed(vec![FilePath::from(
            "missing.absent".to_owned(),
        )]));
        let missing_report = missing_uc
            .query(missing_request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let missing_nonempty = missing_report
            .unread
            .iter()
            .any(|unread| unread.path.as_ref() == "missing.absent" && !unread.reason.0.is_empty());
        let mut captured = observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        captured.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(CorpusRunEvidence {
            root_usable,
            files: captured,
            missing_nonempty,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        memory::verify_corpus_observations("query.corpus.ignore", true, expected, actual, checks);
    }
}
