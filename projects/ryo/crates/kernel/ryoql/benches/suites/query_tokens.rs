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
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use ryo_ryoql::{
    program_line::{
        interface::ProgramLineServicePort,
        types::{FragmentLine, ProgramLine},
    },
    query_syntax::{interface::QuerySyntaxServicePort, types::WrittenOperand},
    query_tokens::{
        interface::QueryTokensServicePort,
        types::{Keyword, Mark},
    },
};
use winnow::stream::LocatingSlice;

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
                        let operation = <&str>::from(QueryView::from((&call.name).as_ref()));
                        for arg in &call.arguments {
                            rows.push(format!(
                                "query_tokens\t{id}\t{operation}\t{}",
                                <&str>::from(QueryView::from((&arg.name).as_ref()))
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
pub(super) fn verify_grammar() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let mut input = LocatingSlice::new("select rows");
    let keyword_result = tokens.keyword(Keyword::Select)(&mut input);
    assert_eq!(keyword_result.expect("keyword").0, "select");
    assert_eq!(*input, " rows");
    let mark_result = tokens.mark(Mark::Different);
    assert_eq!(
        mark_result(&mut LocatingSlice::new("!=")).expect("mark").0,
        "!="
    );
    let word_result = tokens.word(&mut LocatingSlice::new("abc-1"));
    assert_eq!(word_result.expect("word").0, "abc-1");
    let name_or_string_result = tokens.name_or_string(&mut LocatingSlice::new("rows"));
    assert_eq!(name_or_string_result.expect("name").0, "rows");
    let quoted_result = tokens.quoted(&mut LocatingSlice::new("\"a b\""));
    assert_eq!(quoted_result.expect("quoted").0, "a b");
    let string_result = tokens.string(&mut LocatingSlice::new("\"tree\""));
    assert_eq!(string_result.expect("literal").as_ref(), "tree");
    let number_result = tokens.number(&mut LocatingSlice::new("43"));
    assert_eq!(i64::from(number_result.expect("number")), 43);
    let column_reference_result = tokens.column_reference(&mut LocatingSlice::new("d.kind"));
    assert_eq!(
        column_reference_result.expect("column").column.as_ref(),
        "kind"
    );
    let operand_result = tokens.operand(&mut LocatingSlice::new("$wanted"));
    assert!(
        matches!(operand_result,Ok(WrittenOperand::Parameter(name)) if name.as_ref()=="wanted")
    );
    let function_result = tokens.function(&mut LocatingSlice::new("concat(a,b)"));
    assert_eq!(function_result.expect("function").arguments.len(), 2);
    let call_result = tokens.call(&mut LocatingSlice::new("keep(nodes=rows)"));
    assert_eq!(call_result.expect("call").arguments.len(), 1);
    let expressions = ryo_ryoql::query_syntax::factory::new(tokens, Off);
    let expression_result = expressions.expression(&mut LocatingSlice::new("select * from nodes"));
    assert!(matches!(expression_result, Ok(Expression::Select(_))));
    let lines = ryo_ryoql::program_line::factory::new(
        expressions,
        ryo_ryoql::query_tokens::factory::new(Off),
        Off,
    );
    let line_result = lines.line(&mut LocatingSlice::new("let x=keep();"));
    assert!(matches!(line_result, Ok(ProgramLine::Step(_))));
    let parsed = lines.fragment_line(&mut LocatingSlice::new("return x;"));
    assert!(matches!(parsed, Ok(FragmentLine::Return(_))));
}
