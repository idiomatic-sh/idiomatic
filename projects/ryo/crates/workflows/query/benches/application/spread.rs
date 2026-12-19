//! Replay the `spread` application service across all four corpora with two real closed groups
//! via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use ryo_language::author::types::GivenProjectInventory;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, MemoryFile, QueryConfig, QueryGlob, QueryWorkers,
    SchedulerSelection, SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Prepared state for [`SpreadReplay`].
pub(crate) struct SpreadState {
    /// Corpus files loaded into memory.
    files: Vec<MemoryFile>,
    /// Component-selected kit observing `query.spread.cross_file`.
    kit: ComponentKit,
}

impl SpreadState {
    /// Runs the two-slot cross-file spread workload through `ryo_query::factory::new`.
    fn spread(&mut self) -> Result<Vec<String>, ReplayError> {
        let file_count = self.files.len();
        let first_path = self
            .files
            .first()
            .ok_or_else(|| ReplayError::new("spread fixture requires at least one file"))?
            .path
            .as_ref()
            .to_owned();
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: std::mem::take(&mut self.files),
                inventory: GivenProjectInventory::default(),
            },
            scheduler: SchedulerSelection::Rayon(QueryWorkers(2_u32)),
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (uc, _scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config,
            None,
            self.kit.clone(),
        );
        let id_a = RuleId::try_from(WrittenText::from("spread_a".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let id_b = RuleId::try_from(WrittenText::from("spread_b".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rule_a = memory::make_query_rule("cross_file")?;
        rule_a.path_filter.include = vec![QueryGlob(first_path)];
        let rule_b = memory::make_query_rule("cross_file")?;
        let mut rules = BTreeMap::new();
        let _p1 = rules.insert(id_a.clone(), rule_a);
        let _p2 = rules.insert(id_b.clone(), rule_b);
        let request = memory::walked_request(PathBuf::from("/repo"), rules);
        let report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        // Preserve actual emitted rule order so reordering fails the oracle.
        let mut seen_order: Vec<(RuleId, usize)> = Vec::new();
        for row in &report.rows {
            if let Some(last) = seen_order.last_mut()
                && last.0 == row.rule_id
            {
                last.1 += 1_usize;
            } else {
                seen_order.push((row.rule_id.clone(), 1_usize));
            }
        }
        let ordered: Vec<String> = seen_order
            .iter()
            .enumerate()
            .map(|(ix, (id, count))| format!("{ix}:{id}:{count}"))
            .collect();
        Ok(vec![format!(
            "query.spread\tfiles={file_count}\tanswers={}\torder={}",
            seen_order.len(),
            ordered.join(",")
        )])
    }
}

/// Replay case for the scheduler-backed cross-file spread service executed via
/// `ryo_query::factory::new`.
pub(crate) struct SpreadReplay;

impl ReplayCase<RecordingKit> for SpreadReplay {
    const OPERATION: OperationId = OperationId::new("query.spread");
    type Prepared = SpreadState;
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
        let expected = memory::expected_lines(capture, "query.spread\t")?;
        Ok(Preparation {
            prepared: SpreadState {
                files: memory::memory_corpus_files(&fixture),
                kit: kit.at_point("query.spread.cross_file"),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.spread()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.spread summary", expected, &rows),
            Err(err) => checks.check("query.spread summary", Err(err)),
        }
    }
}
