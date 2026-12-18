//! Replay the `memory` outbound port adapter across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::InnerOff;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::GivenProjectInventory;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, MaxRows, MemorySelection, QueryBasisPoints, QueryConfig,
    QueryHeadingsSelection, QueryMemoryBytes, RunRequest, SchedulerSelection,
    SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use std::path::PathBuf;

/// Prepared state for [`MemoryReplay`].
pub(crate) struct MemoryState {
    /// Policy fixed before the timed probe.
    policy: MemorySelection,
    /// Component-selected measurement kit.
    kit: ComponentKit,
}

/// Replay case for the `memory/sysinfo` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct MemoryReplay;

impl ReplayCase<RecordingKit> for MemoryReplay {
    const OPERATION: OperationId = OperationId::new("query.memory");
    type Prepared = MemoryState;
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
        let bps =
            u16::try_from(5000_usize.saturating_add(fixture.files.len().saturating_mul(100_usize)))
                .map_err(|err| ReplayError::new(err.to_string()))?;
        let expected = memory::expected_lines(capture, "query.memory\t")?;
        Ok(Preparation {
            prepared: MemoryState {
                policy: MemorySelection::SysinfoFractionBps(QueryBasisPoints(bps)),
                kit: kit.at_point("memory.budget"),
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
            memory: state.policy.clone(),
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
        let budget_pos = matches!(uc.check_budget(), Ok(BudgetCheck::Fits));
        let zero_config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: Vec::new(),
                inventory: GivenProjectInventory::default(),
            },
            memory: MemorySelection::SysinfoBytes(QueryMemoryBytes(0_u64)),
            headings: QueryHeadingsSelection::Empty,
            scheduler: SchedulerSelection::Sequential,
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (uc_zero, _zero_scans) =
            fixtures::build_replay_use_case(ReplayProgramsLoad::new(), zero_config, None, InnerOff);
        let resident_pos = matches!(uc_zero.check_budget(), Ok(BudgetCheck::Exceeds));
        Ok(vec![format!(
            "query.memory\tbudget_pos={budget_pos}\tresident_pos={resident_pos}"
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.memory summary", expected, &rows),
            Err(err) => checks.check("query.memory summary", Err(err)),
        }
    }
}

/// Exact byte budget observed through `QueryUseCase::rows`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ObservedBudgetBytes(pub(crate) u64);

/// One budget request without the separate process probe.
pub(crate) struct ExactBudgetReplay<const UNBOUNDED: bool>;

impl<const UNBOUNDED: bool> Counterexample<ExactBudgetReplay<UNBOUNDED>> for ObservedBudgetBytes {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.0 ^= 1_u64;
        Ok(())
    }
}

impl<const UNBOUNDED: bool> ReplayCase<RecordingKit> for ExactBudgetReplay<UNBOUNDED> {
    const OPERATION: OperationId = OperationId::new(if UNBOUNDED {
        "query.memory.unbounded"
    } else {
        "query.memory.bytes"
    });
    type Prepared = MemoryState;
    type Expected = ObservedBudgetBytes;
    type Output<'a>
        = Result<ObservedBudgetBytes, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let rows = memory::expected_lines(capture, "query.budget\t")?;
        let [row] = rows.as_slice() else {
            return Err(ReplayError::new("expected one captured budget"));
        };
        let recorded = row
            .split('\t')
            .find_map(|part| part.strip_prefix("bytes="))
            .and_then(|bytes| bytes.parse::<u64>().ok())
            .ok_or_else(|| ReplayError::new("missing budget byte count"))?;
        let fixture = memory::load_corpus(capture)?;
        let bytes: usize = fixture.files.iter().map(|file| file.bytes().len()).sum();
        Ok(Preparation {
            prepared: MemoryState {
                policy: if UNBOUNDED {
                    MemorySelection::SysinfoUnbounded
                } else {
                    MemorySelection::SysinfoBytes(QueryMemoryBytes(
                        u64::try_from(bytes).map_err(|err| ReplayError::new(err.to_string()))?,
                    ))
                },
                kit: kit.at_point("memory.budget"),
            },
            expected: ObservedBudgetBytes(if UNBOUNDED { u64::MAX } else { recorded }),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: Vec::new(),
                inventory: GivenProjectInventory::default(),
            },
            memory: state.policy.clone(),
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
        let outcome = uc.rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![memory::make_query("filesystem.line-count")?],
            limit: MaxRows::from(1_usize),
        });
        match outcome {
            Ok(_) if UNBOUNDED => Ok(ObservedBudgetBytes(u64::MAX)),
            Err(QueryError::MemoryBudgetExceeded { budget, .. }) if !UNBOUNDED => {
                Ok(ObservedBudgetBytes(budget))
            }
            other => Err(ReplayError::new(format!(
                "unexpected exact budget outcome: {other:?}"
            ))),
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "exact budget bytes",
            match actual {
                Ok(bytes) if bytes == *expected => Ok(()),
                other => Err(ReplayError::new(format!(
                    "expected {expected:?}, observed {other:?}"
                ))),
            },
        );
    }
}
