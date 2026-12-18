//! Replay the `cache/discard` outbound adapter across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory as mem;
use crate::outbound::corpus::memory::CorpusFixture;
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
            config,
            None,
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("cache_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, mem::make_query_rule("filesystem.line-count")?);
        let request = mem::walked_request(PathBuf::from("discard"), rules);
        let _report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let scanned = scans.load(Ordering::SeqCst);
        let expected_files = state.fixture.files.len();
        if scanned != expected_files {
            return Err(ReplayError::new(format!(
                "expected {expected_files} cold scans with discard cache, observed {scanned}"
            )));
        }
        Ok(vec!["query.cache.discard\tscopes=0".to_owned()])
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
