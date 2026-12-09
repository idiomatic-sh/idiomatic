//! Replay the `memory` outbound port adapter across all four corpora.

use crate::outbound::corpus::memory::{expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_query::outbound::memory::factory::sysinfo as sysinfo_memory;
use ryo_query::outbound::memory::interface::MemoryPort as _;
use ryo_query::outbound::memory::types::{BudgetBasisPoints, MemoryBudget};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`MemoryReplay`].
pub(crate) struct MemoryState<I> {
    /// Corpus file count used to vary requested budget basis points deterministically.
    files: usize,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `MemoryPort::{budget, resident_bytes}`.
pub(crate) struct MemoryReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for MemoryReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.memory");
    type Prepared = MemoryState<I>;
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
        let expected = expected_lines(capture, "query.memory\t")?;
        Ok(Preparation {
            prepared: MemoryState {
                files: fixture.files.len(),
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let bps = u16::try_from(5000_usize.saturating_add(state.files.saturating_mul(100)))
            .unwrap_or(9000_u16);
        let adapter = sysinfo_memory(
            MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(bps)),
            state.kit.clone(),
        );
        let budget = adapter
            .budget()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let resident = adapter
            .resident_bytes()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(vec![format!(
            "query.memory\tbudget_pos={}\tresident_pos={}",
            budget.0 > 0,
            resident.0 > 0
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.memory summary", expected, &rows),
            Err(err) => checks.check("query.memory summary", Err(err)),
        }
    }
}
