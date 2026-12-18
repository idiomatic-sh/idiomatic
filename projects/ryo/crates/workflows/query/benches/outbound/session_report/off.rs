//! Replay the `session_report/off` outbound adapter across all four corpora via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use crate::report_events::Events;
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

/// Prepared state for [`OffReplay`].
pub(crate) struct OffState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Component-selected kit observing `session_report.round`.
    kit: ComponentKit,
}

/// Replay case for the `session_report/off` outbound adapter executed via
/// `ryo_query::factory::new`.
pub(crate) struct OffReplay;

impl ReplayCase<RecordingKit> for OffReplay {
    const OPERATION: OperationId = OperationId::new("query.session_report.off");
    type Prepared = OffState;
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
        let expected = memory::expected_lines(capture, "query.session_report.off\t")?;
        Ok(Preparation {
            prepared: OffState {
                fixture,
                kit: kit.at_point("session_report.round"),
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
        let (uc, _scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config,
            None,
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("off_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, memory::make_query_rule("filesystem.line-count")?);
        let request = memory::walked_request(PathBuf::from("session-off"), rules);
        let events = Events::default();
        let mut outcome = Ok(());
        events.observe(|| {
            if let Err(err) = uc.query(request) {
                outcome = Err(ReplayError::new(err.to_string()));
            }
        });
        outcome?;
        Ok(vec![format!(
            "query.session_report.off\tevents={}",
            events.take().len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => {
                memory::matches_rows(checks, "query.session_report.off events", expected, &rows);
            }
            Err(err) => checks.check("query.session_report.off events", Err(err)),
        }
    }
}
