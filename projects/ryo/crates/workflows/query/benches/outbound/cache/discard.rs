//! Replay the `cache/discard` outbound adapter across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory as mem;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Off;
use ryo_language::author::types::GivenProjectInventory;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCachePersistence, QueryConfig, SchedulerSelection, SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Prepared state for [`DiscardReplay`].
pub(crate) struct DiscardState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Component-selected kit observing `cache.keep`.
    kit: ComponentKit,
}

/// Replay case for the `cache/discard` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct DiscardReplay;

impl ReplayCase<RecordingKit> for DiscardReplay {
    const OPERATION: OperationId = OperationId::new("query.cache.discard");
    type Prepared = DiscardState;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = mem::load_corpus(capture)?;
        let expected = mem::expected_lines(capture, "query.cache.discard\t")?;
        Ok(Preparation {
            prepared: DiscardState {
                fixture,
                kit: kit.at_point("cache.read"),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: mem::memory_corpus_files(&state.fixture),
                inventory: GivenProjectInventory::default(),
            },
            scheduler: SchedulerSelection::Sequential,
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (uc, scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config.clone(),
            None,
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("cache_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, mem::make_query_rule("filesystem.line-count")?);
        let request = mem::walked_request(PathBuf::from("discard"), rules);
        let timed_report = uc
            .query(request.clone())
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let timed_scans = scans.load(Ordering::SeqCst);
        // Verify on a single Discard owner that a second identical call misses rather than hits.
        let (verify_uc, verify_scans) =
            fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, Off);
        let first_report = verify_uc
            .query(request.clone())
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let first_scans = verify_scans.load(Ordering::SeqCst);
        let second_report = verify_uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let second_scans = verify_scans
            .load(Ordering::SeqCst)
            .saturating_sub(first_scans);
        let build_id = verify_uc
            .cache_build_identity()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let snapshot = verify_uc
            .cache_read()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let keep_outcome = verify_uc
            .cache_keep(QueryKeptScopes::default())
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let same_answers = timed_report.rows == first_report.rows
            && timed_report.unread == first_report.unread
            && first_report.rows == second_report.rows
            && first_report.unread == second_report.unread;
        let expected_files = state.fixture.files.len();
        if !same_answers
            || build_id != QueryBuildIdentity::Unscoped
            || snapshot.persistence != QueryCachePersistence::Discard
            || !snapshot.scopes.is_empty()
            || keep_outcome != QueryCacheKeepOutcome::Discarded
            || timed_scans != expected_files
            || first_scans != expected_files
            || second_scans != expected_files
        {
            return Err(ReplayError::new(format!(
                "expected discard cache to miss on every run ({expected_files} each), observed timed={timed_scans}, first={first_scans}, second={second_scans}"
            )));
        }
        Ok(vec![format!(
            "query.cache.discard\tscopes=0\tfirst_scans={first_scans}\tsecond_scans={second_scans}"
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => mem::matches_rows(checks, "query.cache.discard summary", expected, &rows),
            Err(err) => checks.check("query.cache.discard summary", Err(err)),
        }
    }
}
