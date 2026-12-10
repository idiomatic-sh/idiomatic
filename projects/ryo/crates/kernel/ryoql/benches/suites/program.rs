//! Original program phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated fragment identity boundaries expectation.
pub(crate) struct ProgramReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ProgramReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.program");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "program")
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
            "fragment-identity-boundaries",
            |query, rows| {
                let id = &query.source;
                for contract in &query.linked.fragment_contracts {
                    rows.push(format!(
                        "program\t{id}\t{}\t{}\t{}",
                        u64::from(contract.first),
                        u64::from(contract.result),
                        contract.output.columns.len()
                    ));
                }
            },
        );
    }
}
