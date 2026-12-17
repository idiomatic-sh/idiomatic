//! Original linking phase observations reached through the public checker.
use super::check;
use super::check::Input;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_tokens::types::QueryTraceSite;

/// Replay the authenticated linked origin and trace depth expectation.
pub(crate) struct LinkingReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for LinkingReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.linking");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "linking")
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
                        AsRef::<[QueryTraceSite]>::as_ref(&origin.trace).len()
                    ));
                }
            },
        );
    }
}

/// Check the original import and invocation byte ranges on the expanded result.
pub(crate) struct CallLinkReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for CallLinkReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.call-link");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::invocation(capture, kit, "invocation")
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
            "import-and-call-sites",
            |query, rows| {
                for origin in query.linked.step_origins.values() {
                    for site in AsRef::<[QueryTraceSite]>::as_ref(&origin.trace) {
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
