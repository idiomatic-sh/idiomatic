//! Original query tokens phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated written call argument labels expectation.
pub(crate) struct QueryTokensReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for QueryTokensReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.query_tokens");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "query_tokens")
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
            "written-call-argument-labels",
            |query, rows| {
                let id = &query.source;
                for step in &query.root.steps {
                    if let ryo_ryoql::Expression::Call(call) = &step.expression {
                        let operation = <&str>::from(
                            ryo_ryoql::ryo_ql_syntax::service::operation_name_text(&call.name),
                        );
                        for arg in &call.arguments {
                            rows.push(format!(
                                "query_tokens\t{id}\t{operation}\t{}",
                                <&str>::from(
                                    ryo_ryoql::ryo_ql_syntax::service::argument_name_text(
                                        &arg.name
                                    )
                                )
                            ));
                        }
                    }
                }
            },
        );
    }
}

/// Measure the call parser and reuse the expression check for argument names, values, order and span.
pub(crate) struct CallReplay;
impl ReplayCase<ryo_replay::RecordingKit> for CallReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.call-tokens");
    type Prepared = super::ryo_ql_syntax::ReadInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = (
        &'a ryo_ryoql::QuerySourceId,
        Result<ryo_ryoql::WrittenProgram, ryo_ryoql::SyntaxError>,
    );
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::ryo_ql_syntax::written_call(
            capture,
            kit.at_point("ryo_ryoql::query_tokens::service::call"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::ryo_ql_syntax::ReadReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::query_syntax::ExpressionReplay::verify(expected, actual, checks);
    }
}
