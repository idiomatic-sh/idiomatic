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
                        ryo_ryoql::ryo_ql_syntax::service::sites(&origin.trace).len()
                    ));
                }
            },
        );
    }
}

/// Check the original import and invocation byte ranges on the expanded result.
pub(crate) struct CallLinkReplay;
impl ReplayCase<ryo_replay::RecordingKit> for CallLinkReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.call-link");
    type Prepared = Input<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::check::invocation(
            capture,
            kit.at_point("ryo_ryoql::linking::service::link_call"),
            "invocation",
        )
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
            "import-and-call-sites",
            |query, rows| {
                for origin in query.linked.step_origins.values() {
                    for site in ryo_ryoql::ryo_ql_syntax::service::sites(&origin.trace) {
                        rows.push(format!(
                            "invocation\t{}\t{}\t{}\t{}",
                            site.source_id,
                            site.target_id,
                            usize::from(site.span.start),
                            usize::from(site.span.end)
                        ));
                    }
                }
            },
        );
    }
}
