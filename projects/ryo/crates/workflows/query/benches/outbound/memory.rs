//! Replay the `memory` outbound port adapter across all four corpora.
use crate::outbound::corpus::memory;
use instrumentation::Instruments;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::memory::factory as memory_factory;
use ryo_query::outbound::memory::interface::MemoryOutboundPort as _;
use ryo_query::outbound::memory::types::{BudgetBasisPoints, MemoryBudget, MemoryBytes};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use std::marker::PhantomData;

/// Prepared state for [`MemoryReplay`].
pub(crate) struct MemoryState<I> {
    /// Policy fixed before the timed probe.
    policy: MemoryBudget,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `MemoryOutboundPort::{budget, resident_bytes}`.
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
        let fixture = memory::load_corpus(capture)?;
        let bps = u16::try_from(5000_usize.saturating_add(fixture.files.len().saturating_mul(100)))
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let expected = memory::expected_lines(capture, "query.memory\t")?;
        Ok(Preparation {
            prepared: MemoryState {
                policy: MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(bps)),
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = memory_factory::sysinfo(state.policy, state.kit.clone());
        let budget = adapter
            .budget()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let resident = adapter
            .resident_bytes()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        if budget.0 == u64::MAX || resident.0 == u64::MAX {
            return Err(ReplayError::new(
                "fractional budget and resident bytes must be finite",
            ));
        }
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
            Ok(rows) => memory::matches_rows(checks, "query.memory summary", expected, &rows),
            Err(err) => checks.check("query.memory summary", Err(err)),
        }
    }
}

/// One budget request without the separate process probe.
pub(crate) struct ExactBudgetReplay<const UNBOUNDED: bool>;

impl<const UNBOUNDED: bool> Counterexample<ExactBudgetReplay<UNBOUNDED>> for MemoryBytes {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.0 ^= 1;
        Ok(())
    }
}

impl<I: Instruments, const UNBOUNDED: bool> ReplayCase<I> for ExactBudgetReplay<UNBOUNDED> {
    const OPERATION: OperationId = OperationId::new(if UNBOUNDED {
        "query.memory.unbounded"
    } else {
        "query.memory.bytes"
    });
    type Prepared = MemoryState<I>;
    type Expected = MemoryBytes;
    type Output<'a>
        = Result<MemoryBytes, MemoryError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        // The independent reference already records the exact aggregate byte count.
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
                    MemoryBudget::Unbounded
                } else {
                    MemoryBudget::Bytes(MemoryBytes::from(
                        u64::try_from(bytes).map_err(|err| ReplayError::new(err.to_string()))?,
                    ))
                },
                kit,
            },
            expected: MemoryBytes::from(if UNBOUNDED { u64::MAX } else { recorded }),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        memory_factory::sysinfo(state.policy, state.kit.clone()).budget()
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
