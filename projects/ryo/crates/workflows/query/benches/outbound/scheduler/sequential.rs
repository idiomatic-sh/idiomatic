//! Replay the `scheduler/sequential` outbound adapter across all four corpora via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Off;
use ryo_language::author::types::GivenProjectInventory;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, QueryConfig, SchedulerSelection, SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Prepared state for [`SequentialReplay`].
pub(crate) struct SequentialState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Component-selected kit observing `scheduler.spread`.
    kit: ComponentKit,
}

/// Replay case for the `scheduler/sequential` outbound adapter executed via
/// `ryo_query::factory::new`.
pub(crate) struct SequentialReplay;

impl ReplayCase<RecordingKit> for SequentialReplay {
    const OPERATION: OperationId = OperationId::new("query.scheduler.sequential");
    type Prepared = SequentialState;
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
        let expected = memory::expected_lines(capture, "query.scheduler.sequential\t")?;
        Ok(Preparation {
            prepared: SequentialState {
                fixture,
                kit: kit.at_point("scheduler.spread"),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: memory::memory_corpus_files(&state.fixture),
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
        let (verify_uc, _) =
            fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, Off);
        verify_uc
            .verify_scheduler()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let id = RuleId::try_from(WrittenText::from("sched_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, memory::make_query_rule("filesystem.line-count")?);
        let request = memory::walked_request(PathBuf::from("sequential"), rules);
        let report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let owner_jobs = scans.load(Ordering::SeqCst);
        let ordered: Vec<String> = report
            .rows
            .iter()
            .map(|row| format!("{:?}", row.subject))
            .collect();
        Ok(vec![format!(
            "query.scheduler.sequential\towner_jobs={owner_jobs}\toutputs={}\tvalues={}",
            ordered.len(),
            ordered.join(",")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(
                checks,
                "query.scheduler.sequential summary",
                expected,
                &rows,
            ),
            Err(err) => checks.check("query.scheduler.sequential summary", Err(err)),
        }
    }
}
