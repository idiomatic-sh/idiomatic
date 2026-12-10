//! Original query syntax phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated root select and call expressions expectation.
pub(crate) struct QuerySyntaxReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for QuerySyntaxReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.query_syntax");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "query_syntax")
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
            "root-select-and-call-expressions",
            |query, rows| {
                let id = &query.source;
                for step in &query.root.steps {
                    match &step.expression {
                        ryo_ryoql::Expression::Select(select) => rows.push(format!(
                            "query_syntax\t{id}\t{}\tselect\t{}\t{}",
                            step.name.0,
                            matches!(select.join, ryo_ryoql::Joining::Joined(_)),
                            select.filters.len()
                        )),
                        ryo_ryoql::Expression::Call(call) => rows.push(format!(
                            "query_syntax\t{id}\t{}\tcall\t{}",
                            step.name.0,
                            <&str>::from(ryo_ryoql::syntax::service::operation_name_text(
                                &call.name
                            ))
                        )),
                    }
                }
            },
        );
    }
}
