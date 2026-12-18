//! Replay the `cache/memory` outbound adapter across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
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

/// Prepared state for [`MemoryCacheReplay`].
pub(crate) struct MemoryCacheState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Component-selected kit observing `cache.keep`.
    kit: ComponentKit,
}

/// Replay case for the `cache/memory` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct MemoryCacheReplay;

impl ReplayCase<RecordingKit> for MemoryCacheReplay {
    const OPERATION: OperationId = OperationId::new("query.cache.memory");
    type Prepared = MemoryCacheState;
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
        let expected = memory::expected_lines(capture, "query.cache.memory\t")?;
        Ok(Preparation {
            prepared: MemoryCacheState {
                fixture,
                kit: kit.at_point("cache.keep"),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let config = QueryConfig {
            cache: CacheSelection::Memory,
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
            config,
            None,
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("cache_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, memory::make_query_rule("filesystem.line-count")?);
        let request = memory::walked_request(PathBuf::from("memory-cache"), rules);
        let first_report = uc
            .query(request.clone())
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let after_first = scans.load(Ordering::SeqCst);
        let second_report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let after_second = scans.load(Ordering::SeqCst);
        let exact_match = first_report == second_report
            && after_first == state.fixture.files.len()
            && after_second == after_first;
        let total_bytes: usize = state
            .fixture
            .files
            .iter()
            .map(|file| file.bytes().len())
            .sum();
        Ok(vec![format!(
            "query.cache.memory\tscopes={}\tbytes={total_bytes}\tmatch={exact_match}",
            state.fixture.files.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.cache.memory summary", expected, &rows),
            Err(err) => checks.check("query.cache.memory summary", Err(err)),
        }
    }
}
