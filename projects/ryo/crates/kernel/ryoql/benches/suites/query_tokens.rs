//! Original query tokens phase observations reached through the public checker.
use super::check;
use super::check::Input;
use super::query_syntax::ExpressionReplay;
use super::ryo_ql_syntax::{ReadInput, ReadReplay};
use instrumentation::Instruments;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::{CheckError, CheckedQuery, Expression, QuerySourceId, SyntaxError, WrittenProgram};
use std::marker::PhantomData;

/// Replay the authenticated written call argument labels expectation.
pub(crate) struct QueryTokensReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for QueryTokensReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.query_tokens");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "query_tokens")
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
            "written-call-argument-labels",
            |query, rows| {
                let id = &query.source;
                for step in &query.root.steps {
                    if let Expression::Call(call) = &step.expression {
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
impl ReplayCase<RecordingKit> for CallReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.call-tokens");
    type Prepared = ReadInput<ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = (&'a QuerySourceId, Result<WrittenProgram, SyntaxError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::ryo_ql_syntax::written_call(
            capture,
            kit.at_point("ryo_ryoql::query_tokens::service::call"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        ReadReplay::<ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        ExpressionReplay::verify(expected, actual, checks);
    }
}
