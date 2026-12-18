//! Replay the `budget` application service across all four corpora via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use instrumentation::Instruments;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    MemorySelection, QueryConfig, QueryDiagnostic, QueryMemoryBytes,
};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use std::marker::PhantomData;

/// Builds a budget-checking [`QueryUseCase`] for deterministic `(budget, resident)` readings.
fn build_budget_use_case<I>(
    budget: Result<u64, String>,
    resident: Result<u64, String>,
    kit: I,
) -> impl QueryUseCase
where
    I: Instruments + 'static,
{
    let config = QueryConfig {
        memory: MemorySelection::Fixed {
            budget: budget.map(QueryMemoryBytes).map_err(QueryDiagnostic),
            resident: resident.map(QueryMemoryBytes).map_err(QueryDiagnostic),
        },
        ..QueryConfig::default()
    };
    let (uc, _scans) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, kit);
    uc
}

/// Prepared state for [`BudgetReplay`].
pub(crate) struct BudgetState<U> {
    /// Total bytes across corpus files.
    total_bytes: u64,
    /// Pre-built within-budget use case.
    within: U,
    /// Pre-built over-budget use case.
    exceeded: U,
}

/// Replay case for `QueryUseCase::check_budget` across within-limit and over-limit checks.
pub(crate) struct BudgetReplay<I, U>(PhantomData<(I, U)>);

impl<I, U, Bind> ReplayCase<I, (I, Bind)> for BudgetReplay<I, U>
where
    I: Instruments + 'static,
    U: QueryUseCase + 'static,
    Bind: Fn(Result<u64, String>, Result<u64, String>, I) -> U,
{
    const OPERATION: OperationId = OperationId::new("query.budget");
    type Prepared = BudgetState<U>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (I, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let total_bytes = resident_bytes(capture)?;
        let expected = memory::expected_lines(capture, "query.budget\t")?;
        let within = bind(
            Ok(total_bytes.saturating_add(1_u64)),
            Ok(total_bytes),
            kit.clone(),
        );
        let exceeded = bind(Ok(total_bytes.saturating_sub(1_u64)), Ok(total_bytes), kit);
        Ok(Preparation {
            prepared: BudgetState {
                total_bytes,
                within,
                exceeded,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let ok_status = matches!(state.within.check_budget(), Ok(BudgetCheck::Fits));
        let err_status = matches!(state.exceeded.check_budget(), Ok(BudgetCheck::Exceeds));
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
            Ok(rows) => memory::matches_rows(checks, "query.budget summary", expected, &rows),
            Err(err) => checks.check("query.budget summary", Err(err)),
        }
    }
}

/// Binds a budget-checking [`QueryUseCase`] for `performance.rs` registration.
pub(crate) fn bind_budget<I>(
    budget: Result<u64, String>,
    resident: Result<u64, String>,
    kit: I,
) -> impl QueryUseCase
where
    I: Instruments + 'static,
{
    build_budget_use_case(budget, resident, kit)
}

/// Reconstruct the same resident size as the historical two-check workload.
fn resident_bytes(capture: &Capture) -> Result<u64, ReplayError> {
    let fixture = memory::load_corpus(capture)?;
    Ok(fixture
        .files
        .iter()
        .map(|file| u64::try_from(file.bytes().len()).unwrap_or(u64::MAX))
        .sum())
}

/// Independently runnable replay for either observed return path of the budget guard.
pub(crate) struct BudgetCheckReplay<U, const OVER_LIMIT: bool>(PhantomData<U>);

impl<U, const OVER_LIMIT: bool> Counterexample<BudgetCheckReplay<U, OVER_LIMIT>> for BudgetCheck {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match *self {
            Self::Fits => Self::Exceeds,
            Self::Exceeds => Self::Fits,
        };
        Ok(())
    }
}

impl<I, U, Bind, const OVER_LIMIT: bool> ReplayCase<I, (I, Bind)>
    for BudgetCheckReplay<U, OVER_LIMIT>
where
    I: Instruments + 'static,
    U: QueryUseCase + 'static,
    Bind: FnOnce(Result<u64, String>, Result<u64, String>, I) -> U,
{
    const OPERATION: OperationId = OperationId::new(if OVER_LIMIT {
        "query.budget.exceeds"
    } else {
        "query.budget.fits"
    });
    type Prepared = U;
    type Expected = BudgetCheck;
    type Output<'a>
        = Result<BudgetCheck, QueryError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (I, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let bytes = resident_bytes(capture)?;
        let summary = memory::expected_lines(capture, "query.budget\t")?;
        let [line] = summary.as_slice() else {
            return Err(ReplayError::new("expected one historical budget answer"));
        };
        let (limit, answer, field) = if OVER_LIMIT {
            (
                bytes.saturating_sub(1_u64),
                BudgetCheck::Exceeds,
                "exceeded_err=true",
            )
        } else {
            (
                bytes.saturating_add(1_u64),
                BudgetCheck::Fits,
                "within_ok=true",
            )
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
            prepared: bind(Ok(limit), Ok(bytes), kit),
            expected: answer,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.check_budget()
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

/// Replay a failed resident-memory read through the same production budget guard.
pub(crate) struct BudgetReadErrorReplay<U>(PhantomData<U>);

impl<I, U, Bind> ReplayCase<I, (I, Bind)> for BudgetReadErrorReplay<U>
where
    I: Instruments + 'static,
    U: QueryUseCase + 'static,
    Bind: FnOnce(Result<u64, String>, Result<u64, String>, I) -> U,
{
    const OPERATION: OperationId = OperationId::new("query.budget.read_error");
    type Prepared = U;
    type Expected = String;
    type Output<'a>
        = Result<BudgetCheck, QueryError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (I, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let reason = memory::text(capture, "reason.txt")?
            .trim_end_matches('\n')
            .to_owned();
        let expected = memory::text(capture, "expected.txt")?
            .trim_end_matches('\n')
            .to_owned();
        Ok(Preparation {
            prepared: bind(Ok(1000_u64), Err(reason), kit),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.check_budget()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "memory read error",
            match actual {
                Err(QueryError::Io { reason, .. }) if reason == *expected => Ok(()),
                other => Err(ReplayError::new(format!(
                    "expected {expected:?}, observed {other:?}"
                ))),
            },
        );
    }
}
