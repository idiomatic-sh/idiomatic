//! Replay the `budget` application service across all four corpora.

use crate::outbound::corpus::memory::{expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_engine::{BudgetCheck, RuleBudget as _};
use ryo_operators::RuleOrdinal;
use ryo_query::factory::{self, Query};
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::memory::interface::MemoryOutboundPort;
use ryo_query::outbound::memory::types::{MemoryBytes, MemoryFailure};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Deterministic memory adapter reporting corpus total byte count.
#[derive(Clone, Copy)]
pub(crate) struct CorpusMemory(u64);

impl MemoryOutboundPort for CorpusMemory {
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

/// Replay case for `RuleBudget::check`.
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
        let total_bytes = resident_bytes(capture)?;
        let expected = expected_lines(capture, "query.budget\t")?;
        Ok(Preparation {
            prepared: BudgetState { total_bytes, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let within = factory::new((
            CorpusMemory(state.total_bytes),
            MemoryBytes::from(state.total_bytes.saturating_add(1)),
            state.kit.clone(),
        ))
        .budget();
        let exceeded = factory::new((
            CorpusMemory(state.total_bytes),
            MemoryBytes::from(state.total_bytes.saturating_sub(1)),
            state.kit.clone(),
        ))
        .budget();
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

/// Reconstruct the same resident size as the historical two-check workload.
fn resident_bytes(capture: &Capture) -> Result<u64, ReplayError> {
    let fixture = load_corpus(capture)?;
    Ok(fixture
        .files
        .iter()
        .map(|file| u64::try_from(file.bytes().len()).unwrap_or(u64::MAX))
        .sum())
}

/// Independently runnable replay for either observed return path of the budget guard.
pub(crate) struct BudgetCheckReplay<const OVER_LIMIT: bool>;

impl<const OVER_LIMIT: bool> ryo_replay::Counterexample<BudgetCheckReplay<OVER_LIMIT>>
    for BudgetCheck
{
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match *self {
            Self::Fits => Self::Exceeds,
            Self::Exceeds => Self::Fits,
        };
        Ok(())
    }
}

impl<I, const OVER_LIMIT: bool> ReplayCase<I> for BudgetCheckReplay<OVER_LIMIT>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new(if OVER_LIMIT {
        "query.budget.exceeds"
    } else {
        "query.budget.fits"
    });
    type Prepared = Option<Query<(CorpusMemory, MemoryBytes, I)>>;
    type Expected = BudgetCheck;
    type Output<'a>
        = Result<BudgetCheck, ryo_language::ToolMessage>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let bytes = resident_bytes(capture)?;
        let summary = expected_lines(capture, "query.budget\t")?;
        let [line] = summary.as_slice() else {
            return Err(ReplayError::new("expected one historical budget answer"));
        };
        let (limit, answer, field) = if OVER_LIMIT {
            (
                bytes.saturating_sub(1),
                BudgetCheck::Exceeds,
                "exceeded_err=true",
            )
        } else {
            (bytes.saturating_add(1), BudgetCheck::Fits, "within_ok=true")
        };
        let byte_field = format!("bytes={bytes}");
        if !line.split('\t').any(|part| part == byte_field)
            || !line.split('\t').any(|part| part == field)
        {
            return Err(ReplayError::new(format!(
                "budget reference must contain {byte_field} and {field}"
            )));
        }
        Ok(Preparation {
            prepared: Some(factory::new((
                CorpusMemory(bytes),
                MemoryBytes::from(limit),
                kit,
            ))),
            expected: answer,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .take()
            .expect("fresh budget inputs for each sample")
            .budget()
            .check(RuleOrdinal::from(u32::from(OVER_LIMIT)))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "budget verdict",
            match actual {
                Ok(verdict) if verdict == *expected => Ok(()),
                other => Err(ReplayError::new(format!(
                    "expected {expected:?}, observed {other:?}"
                ))),
            },
        );
    }
}

/// A memory port with a deterministic operating-system read error.
pub(crate) struct FailedMemory(MemoryError);

impl MemoryOutboundPort for FailedMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Err(self.0.clone())
    }
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        Err(self.0.clone())
    }
}

/// Replay a failed resident-memory read through the same production budget guard.
pub(crate) struct BudgetReadErrorReplay;

impl<I> ReplayCase<I> for BudgetReadErrorReplay
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.budget.read_error");
    type Prepared = Option<Query<(FailedMemory, MemoryBytes, I)>>;
    type Expected = String;
    type Output<'a>
        = Result<BudgetCheck, ryo_language::ToolMessage>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let reason =
            crate::outbound::corpus::memory::text(capture, "reason.txt")?.trim_end_matches('\n');
        let expected = crate::outbound::corpus::memory::text(capture, "expected.txt")?
            .trim_end_matches('\n')
            .to_owned();
        let port = FailedMemory(MemoryError::Unreadable {
            reason: MemoryFailure::from(reason.to_owned()),
        });
        Ok(Preparation {
            prepared: Some(factory::new((port, MemoryBytes::from(1000_u64), kit))),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .take()
            .expect("fresh budget inputs for each sample")
            .budget()
            .check(RuleOrdinal::from(2_u32))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "memory read error",
            match actual {
                Err(message) if message.as_ref() == expected => Ok(()),
                other => Err(ReplayError::new(format!(
                    "expected {expected:?}, observed {other:?}"
                ))),
            },
        );
    }
}
