//! Original program line phase observations reached through the public checker.
use super::check;
use super::check::Input;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;

/// Replay the authenticated written emit subject key range expectation.
pub(crate) struct ProgramLineReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for ProgramLineReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.program_line");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "program_line")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check::compare(
            expected,
            actual,
            checks,
            "written-emit-subject-key-range",
            |query, rows| {
                let id = &query.source;
                let emit = &query.root.emit;
                let keys = emit
                    .key
                    .iter()
                    .map(AsRef::as_ref)
                    .collect::<Vec<_>>()
                    .join(",");
                rows.push(format!(
                    "program_line\t{id}\t{}\t{}\t{}\t{}\t{}",
                    emit.step.0,
                    emit.subject.as_ref(),
                    keys,
                    usize::from(emit.span.start),
                    usize::from(emit.span.end)
                ));
            },
        );
    }
}

/// Read the measured root's emit and verify its written step, subject, ordered keys and span.
pub(crate) struct EmitReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for EmitReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.emit-line");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::primary(capture, kit, "program_line")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ProgramLineReplay as ReplayCase<K, I>>::verify(expected, actual, checks);
    }
}
