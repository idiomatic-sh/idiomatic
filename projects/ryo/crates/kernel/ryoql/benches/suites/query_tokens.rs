//! Original query tokens phase observations reached through the public checker.
use super::check;
use super::check::Input;
use super::query_syntax::ExpressionReplay;
use super::ryo_ql_syntax::{ReadInput, ReadReplay};
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_tokens::types::QueryCursor;
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use ryo_ryoql::{
    program_line::{
        interface::ProgramLineServicePort as _,
        types::{FragmentLine, ProgramLine},
    },
    query_syntax::{interface::QuerySyntaxServicePort as _, types::WrittenOperand},
    query_tokens::{
        interface::QueryTokensServicePort as _,
        types::{Keyword, Mark},
    },
};

/// Replay the authenticated written call argument labels expectation.
pub(crate) struct QueryTokensReplay;
impl<I: CheckServicePort + 'static> ReplayCase<RecordingKit, I> for QueryTokensReplay {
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
                        let operation = <&str>::from(QueryView::from(call.name.as_ref()));
                        for arg in &call.arguments {
                            rows.push(format!(
                                "query_tokens\t{id}\t{operation}\t{}",
                                <&str>::from(QueryView::from(arg.name.as_ref()))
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
impl<I: RyoQlSyntaxServicePort + 'static> ReplayCase<RecordingKit, I> for CallReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.call-tokens");
    type Prepared = ReadInput<I>;
    type Expected = Vec<String>;
    type Output<'a> = (&'a QuerySourceId, Result<WrittenProgram, SyntaxError>);
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::ryo_ql_syntax::written_call(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <ReadReplay as ReplayCase<RecordingKit, I>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ExpressionReplay as ReplayCase<RecordingKit, I>>::verify(expected, actual, checks);
    }
}

/// Check independent token and expression boundaries before timing the integrated parser.
pub(super) fn verify_grammar() -> Result<(), ReplayError> {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let mut input = QueryCursor::from("select rows");
    let keyword_result = tokens.keyword(Keyword::Select)(&mut input);
    if keyword_result
        .map_err(|error| ReplayError::new(format!("expected keyword: {error:?}")))?
        .0
        != "select"
    {
        return Err(ReplayError::new("unexpected keyword_result"));
    }
    if <&str>::from(input) != " rows" {
        return Err(ReplayError::new("unexpected input"));
    }
    let mut mark_result = tokens.mark(Mark::Different);
    if mark_result(&mut QueryCursor::from("!="))
        .map_err(|error| ReplayError::new(format!("expected mark: {error:?}")))?
        .0
        != "!="
    {
        return Err(ReplayError::new("unexpected comparison mark"));
    }
    drop(mark_result);
    let word_result = tokens.word(&mut QueryCursor::from("abc-1"));
    if word_result
        .map_err(|error| ReplayError::new(format!("expected word: {error:?}")))?
        .0
        != "abc-1"
    {
        return Err(ReplayError::new("unexpected word_result"));
    }
    let name_or_string_result = tokens.name_or_string(&mut QueryCursor::from("rows"));
    if name_or_string_result
        .map_err(|error| ReplayError::new(format!("expected name: {error:?}")))?
        .0
        != "rows"
    {
        return Err(ReplayError::new("unexpected name_or_string_result"));
    }
    let quoted_result = tokens.quoted(&mut QueryCursor::from("\"a b\""));
    if quoted_result
        .map_err(|error| ReplayError::new(format!("expected quoted: {error:?}")))?
        .0
        != "a b"
    {
        return Err(ReplayError::new("unexpected quoted_result"));
    }
    let string_result = tokens.string(&mut QueryCursor::from("\"tree\""));
    if string_result
        .map_err(|error| ReplayError::new(format!("expected literal: {error:?}")))?
        .as_ref()
        != "tree"
    {
        return Err(ReplayError::new("unexpected string_result"));
    }
    let number_result = tokens.number(&mut QueryCursor::from("43"));
    if i64::from(
        number_result.map_err(|error| ReplayError::new(format!("expected number: {error:?}")))?,
    ) != 43
    {
        return Err(ReplayError::new("unexpected i64 from number_result"));
    }
    let column_reference_result = tokens.column_reference(&mut QueryCursor::from("d.kind"));
    if column_reference_result
        .map_err(|error| ReplayError::new(format!("expected column: {error:?}")))?
        .column
        .as_ref()
        != "kind"
    {
        return Err(ReplayError::new("unexpected column_reference_result"));
    }
    let operand_result = tokens.operand(&mut QueryCursor::from("$wanted"));
    if !(matches!(operand_result,Ok(WrittenOperand::Parameter(name)) if name.as_ref()=="wanted")) {
        return Err(ReplayError::new("unexpected operand_result"));
    }
    let function_result = tokens.function(&mut QueryCursor::from("concat(a,b)"));
    if function_result
        .map_err(|error| ReplayError::new(format!("expected function: {error:?}")))?
        .arguments
        .len()
        != 2
    {
        return Err(ReplayError::new("unexpected function_result"));
    }
    let call_result = tokens.call(&mut QueryCursor::from("keep(nodes=rows)"));
    if call_result
        .map_err(|error| ReplayError::new(format!("expected call: {error:?}")))?
        .arguments
        .len()
        != 1
    {
        return Err(ReplayError::new("unexpected call_result"));
    }
    let expressions = ryo_ryoql::query_syntax::factory::new(tokens, Off);
    let expression_result = expressions.expression(&mut QueryCursor::from("select * from nodes"));
    if !(matches!(expression_result, Ok(Expression::Select(_)))) {
        return Err(ReplayError::new("unexpected expression_result"));
    }
    let lines = ryo_ryoql::program_line::factory::new(
        expressions,
        ryo_ryoql::query_tokens::factory::new(Off),
        Off,
    );
    let line_result = lines.line(&mut QueryCursor::from("let x=keep();"));
    if !(matches!(line_result, Ok(ProgramLine::Step(_)))) {
        return Err(ReplayError::new("unexpected line_result"));
    }
    let parsed = lines.fragment_line(&mut QueryCursor::from("return x;"));
    if !(matches!(parsed, Ok(FragmentLine::Return(_)))) {
        return Err(ReplayError::new("unexpected parsed"));
    }
    Ok(())
}
