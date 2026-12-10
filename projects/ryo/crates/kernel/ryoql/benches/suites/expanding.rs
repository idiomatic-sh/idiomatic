//! Original expanding phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated ordered expanded step names expectation.
pub(crate) struct ExpandingReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ExpandingReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.expanding");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "expanding")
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
            "ordered-expanded-step-names",
            |query, rows| {
                let id = &query.source;
                for step in &query.linked.steps {
                    rows.push(format!("expanding\t{id}\t{}", step.name.0));
                }
            },
        );
    }
}
