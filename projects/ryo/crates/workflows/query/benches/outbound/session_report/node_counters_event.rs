//! Replay the `session_report/node_counters_event` outbound adapter across all four corpora via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::{ReplayCounters, ReplayProgramsLoad};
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
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Captured step-run and node-creation counters from `session-counters.capture`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CapturedCounters {
    /// Executed plan steps in the recorded round.
    step_runs: u64,
    /// Constructed nodes in the recorded round.
    nodes_made: u64,
}

/// Prepared state for [`NodeCountersEventReplay`].
pub(crate) struct NodeCountersEventState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Captured step-run and node counters from `session-counters.capture`.
    counters: ReplayCounters,
    /// Component-selected kit observing `session_report.round`.
    kit: ComponentKit,
}

/// Replay case for the `session_report/node_counters_event` outbound adapter executed via
/// `ryo_query::factory::new`.
pub(crate) struct NodeCountersEventReplay;

impl ReplayCase<RecordingKit> for NodeCountersEventReplay {
    const OPERATION: OperationId = OperationId::new("query.session_report.node_counters_event");
    type Prepared = NodeCountersEventState;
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
        let raw: CapturedCounters =
            serde_json::from_slice(capture.file("session-counters.capture")?)
                .map_err(|err| ReplayError::new(err.to_string()))?;
        let expected =
            memory::expected_lines(capture, "query.session_report.node_counters_event\t")?;
        Ok(Preparation {
            prepared: NodeCountersEventState {
                fixture,
                counters: ReplayCounters {
                    step_runs: raw.step_runs,
                    nodes_made: raw.nodes_made,
                },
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
            session_report: SessionReportSelection::NodeCountersEvent,
            ..QueryConfig::default()
        };
        let (uc, _scans) = fixtures::build_replay_use_case_with_counters(
            ReplayProgramsLoad::new(),
            config,
            state.counters,
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("event_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, memory::make_query_rule("filesystem.line-count")?);
        let request = memory::walked_request(PathBuf::from("node-counters"), rules);
        let events = Events::default();
        let mut outcome = Ok(());
        events.observe(|| {
            if let Err(err) = uc.query(request) {
                outcome = Err(ReplayError::new(err.to_string()));
            }
        });
        outcome?;
        Ok(events
            .take()
            .into_iter()
            .map(|event| format!("query.session_report.node_counters_event\t{event}"))
            .collect())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(
                checks,
                "query.session_report.node_counters_event events",
                expected,
                &rows,
            ),
            Err(err) => checks.check("query.session_report.node_counters_event events", Err(err)),
        }
    }
}
