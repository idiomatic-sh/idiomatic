//! Replay the `query_headings` outbound port adapter across all four corpora via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory as mem;
use crate::outbound::corpus::memory::CorpusFixture;
use ryo_language::author::types::GivenProjectInventory;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, MaxRows, MemorySelection, QueryConfig, QueryHeadingsSelection,
    RunRequest, SchedulerSelection, SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::path::PathBuf;

/// Prepared state for [`QueryHeadingsReplay`].
pub(crate) struct QueryHeadingsState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Component-selected kit observing `query_headings.resolve`.
    kit: ComponentKit,
}

/// Replay case for the `query_headings/empty` outbound adapter executed via
/// `ryo_query::factory::new`.
pub(crate) struct QueryHeadingsReplay;

impl ReplayCase<RecordingKit> for QueryHeadingsReplay {
    const OPERATION: OperationId = OperationId::new("query.query_headings");
    type Prepared = QueryHeadingsState;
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
        let expected = mem::expected_lines(capture, "query.query_headings\t")?;
        Ok(Preparation {
            prepared: QueryHeadingsState {
                fixture,
                kit: kit.at_point("query_headings.resolve"),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: Vec::new(),
                inventory: GivenProjectInventory::default(),
            },
            memory: MemorySelection::SysinfoUnbounded,
            headings: QueryHeadingsSelection::Empty,
            scheduler: SchedulerSelection::Sequential,
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (uc, _scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config,
            None,
            state.kit.clone(),
        );
        let first_query = state
            .fixture
            .rules
            .first()
            .map_or("filesystem.line-count", |rule| rule.query.as_str());
        let report = uc
            .rows(RunRequest {
                root: PathBuf::from("/repo"),
                queries: vec![mem::make_query(first_query)?],
                limit: MaxRows::from(1_usize),
            })
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let extra_headings = report.columns.len().saturating_sub(2_usize);
        Ok(vec![format!(
            "query.query_headings\tqueries={}\theadings={extra_headings}",
            state.fixture.rules.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => mem::matches_rows(checks, "query.query_headings summary", expected, &rows),
            Err(err) => checks.check("query.query_headings summary", Err(err)),
        }
    }
}
