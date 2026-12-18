//! Replay the `refusal` outbound port adapter across all four corpora via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use ryo_language::author::types::GivenProjectInventory;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, QueryConfig, RefusalSelection, SchedulerSelection,
    SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Prepared state for [`RefusalReplay`].
pub(crate) struct RefusalState {
    /// Component-selected kit observing `refusal.explain`.
    kit: ComponentKit,
}

/// Replay case for the `refusal/unspanned` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct RefusalReplay;

impl ReplayCase<RecordingKit> for RefusalReplay {
    const OPERATION: OperationId = OperationId::new("query.refusal");
    type Prepared = RefusalState;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let _fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.refusal\t")?;
        Ok(Preparation {
            prepared: RefusalState {
                kit: kit.at_point("refusal.explain"),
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
            refusal: RefusalSelection::Unspanned,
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
        let id = RuleId::try_from(WrittenText::from("broken_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, memory::make_query_rule("???")?);
        let request = memory::walked_request(PathBuf::from("refusal"), rules);
        let result = uc.query(request);
        let unspanned = matches!(result, Err(QueryError::Unrunnable { .. }));
        Ok(vec![format!("query.refusal\tunspanned={unspanned}")])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.refusal summary", expected, &rows),
            Err(err) => checks.check("query.refusal summary", Err(err)),
        }
    }
}
