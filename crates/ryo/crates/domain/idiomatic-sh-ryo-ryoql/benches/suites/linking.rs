//! Original linking phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated linked origin and trace depth expectation.
pub(crate) struct LinkingReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for LinkingReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.linking");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "linking")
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
            "linked-origin-and-trace-depth",
            |query, rows| {
                let id = &query.source;
                for (identity, origin) in &query.linked.step_origins {
                    rows.push(format!(
                        "linking\t{id}\t{}\t{}\t{}\t{}\t{}",
                        u64::from(*identity),
                        origin.source_id,
                        usize::from(origin.span.start),
                        usize::from(origin.span.end),
                        ryo_ryoql::syntax::service::sites(&origin.trace).len()
                    ));
                }
            },
        );
    }
}
