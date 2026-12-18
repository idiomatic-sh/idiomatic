//! Replay the `path_globs` outbound port adapter across all four corpora via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use ryo_language::author::types::GivenProjectInventory;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, QueryConfig, QueryGlob, SchedulerSelection,
    SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// Prepared state for [`PathGlobsReplay`].
pub(crate) struct PathGlobsState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Component-selected kit observing `path_globs.select`.
    kit: ComponentKit,
}

/// Replay case for the `path_globs/globset` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct PathGlobsReplay;

impl ReplayCase<RecordingKit> for PathGlobsReplay {
    const OPERATION: OperationId = OperationId::new("query.path_globs");
    type Prepared = PathGlobsState;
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
        let expected = memory::expected_lines(capture, "query.path_globs\t")?;
        Ok(Preparation {
            prepared: PathGlobsState {
                fixture,
                kit: kit.at_point("path_globs.select"),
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
        let observed = Arc::new(Mutex::new(Vec::new()));
        let (uc, _scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config,
            Some(Arc::clone(&observed)),
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("glob_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rule = memory::make_query_rule("filesystem.line-count")?;
        rule.path_filter.include = state.fixture.globs.iter().cloned().map(QueryGlob).collect();
        rule.path_filter.exclude = state
            .fixture
            .excludes
            .iter()
            .cloned()
            .map(QueryGlob)
            .collect();
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, rule);
        let request = memory::walked_request(PathBuf::from("globs"), rules);
        let _report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let mut selected_paths: Vec<String> = observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        selected_paths.sort();
        Ok(vec![format!(
            "query.path_globs\tmatched={}\tpaths={}",
            selected_paths.len(),
            selected_paths.join(",")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.path_globs summary", expected, &rows),
            Err(err) => checks.check("query.path_globs summary", Err(err)),
        }
    }
}
