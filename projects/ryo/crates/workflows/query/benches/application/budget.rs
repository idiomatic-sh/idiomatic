//! Replay the `budget` application service across all four corpora.

use crate::outbound::corpus::memory::{expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_engine::{BudgetCheck, RuleBudget as _};
use ryo_operators::RuleOrdinal;
use ryo_query::application::budget::service::ResidentBudget;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::memory::interface::MemoryPort;
use ryo_query::outbound::memory::types::MemoryBytes;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Deterministic memory adapter reporting corpus total byte count.
#[derive(Clone, Copy)]
struct CorpusMemory(u64);

impl MemoryPort for CorpusMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(MemoryBytes::from(self.0.saturating_mul(2)))
    }
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(MemoryBytes::from(self.0))
    }
}

/// Prepared state for [`BudgetReplay`].
pub(crate) struct BudgetState<I> {
    /// Total bytes across corpus files.
    total_bytes: u64,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `ResidentBudget::check`.
pub(crate) struct BudgetReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for BudgetReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.budget");
    type Prepared = BudgetState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.budget\t")?;
        let total_bytes: u64 = fixture
            .files
            .iter()
            .map(|file| u64::try_from(file.bytes().len()).unwrap_or(u64::MAX))
            .sum();
        Ok(Preparation {
            prepared: BudgetState { total_bytes, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let within = ResidentBudget::new(
            CorpusMemory(state.total_bytes),
            MemoryBytes::from(state.total_bytes.saturating_add(1)),
            state.kit.clone(),
        );
        let exceeded = ResidentBudget::new(
            CorpusMemory(state.total_bytes),
            MemoryBytes::from(state.total_bytes.saturating_sub(1)),
            state.kit.clone(),
        );
        let ok_status = matches!(
            within.check(RuleOrdinal::from(0_u32)),
            Ok(BudgetCheck::Fits)
        );
        let err_status = matches!(
            exceeded.check(RuleOrdinal::from(1_u32)),
            Ok(BudgetCheck::Exceeds)
        );
        Ok(vec![format!(
            "query.budget\tbytes={}\twithin_ok={ok_status}\texceeded_err={err_status}",
            state.total_bytes
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.budget summary", expected, &rows),
            Err(err) => checks.check("query.budget summary", Err(err)),
        }
    }
}
