//! Original program line phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated written emit subject key range expectation.
pub(crate) struct ProgramLineReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ProgramLineReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.program_line");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "program_line")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::check::compare(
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
