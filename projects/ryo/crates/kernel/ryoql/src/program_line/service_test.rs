//! A generic written call preserves the order of its key list.
use crate::program_line::interface::ProgramLineServicePort;
use crate::program_line::types::ProgramLine;
use crate::query_syntax::interface::QuerySyntaxServicePort;
use crate::query_syntax::types::ArgumentValue as Argument;
use crate::query_syntax::types::Expression;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use winnow::Parser as _;

#[test]
fn ordered_dfs_uses_generic_call_and_key_list_grammar() {
    let program = crate::cases_test::parser().read("let walks = ordered-dfs(from=roots,root=root,edges=edges,source=source,destination=destination,order=position,edge=base,keys=[context,\"file\"],output=visit); emit walks subject file key(base,visit);".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Call(call) = &program.steps[0].expression else {
        panic!("DFS is a generic call");
    };
    assert_eq!(call.name.as_ref(), "ordered-dfs");
    let keys = &call
        .arguments
        .iter()
        .find(|argument| argument.name.as_ref() == "keys")
        .unwrap()
        .value;
    assert!(matches!(keys,Argument::List(values) if values.len()==2));
}

#[test]
fn step_line_reports_the_original_span_and_emits_the_written_name() {
    let text = "let rows=project(from=items);";
    let mut cursor = QueryCursor::from(text);
    let row = {
        crate::program_line::factory::new(
            crate::query_syntax::factory::new(crate::query_tokens::factory::new(Off), Off),
            crate::query_tokens::factory::new(Off),
            Off,
        )
        .line(&mut cursor)
    }
    .expect("valid step");
    let ProgramLine::Step(row) = row else {
        panic!("unexpected line")
    };
    assert_eq!(row.name.0.to_string(), "rows");
    assert_eq!(row.span, crate::cases::span(0, text.len()));
}

#[test]
fn emit_requires_a_key_and_preserves_column_order() {
    let kit = Recorder::default();
    let reader = crate::program_line::factory::new(
        crate::query_syntax::factory::new(
            crate::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        crate::query_tokens::factory::new(kit.clone()),
        kit.clone(),
    );
    let emit = reader
        .line(&mut QueryCursor::from(
            "emit hits subject file key(path, span);",
        ))
        .expect("ordered keys");
    let ProgramLine::Emit(emit) = emit else {
        panic!("unexpected line")
    };
    assert_eq!(
        emit.key.iter().map(AsRef::as_ref).collect::<Vec<&str>>(),
        ["path", "span"]
    );
    assert!(matches!(
        reader.line(&mut QueryCursor::from("emit hits subject file key();")),
        Err(GrammarFault::Backtrack)
    ));
    let snapshot = kit.snapshot().expect("balanced emit reads");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_ryoql::program_line::service::emit_line"].calls,
        2
    );
}

/// Interpret a marker as the fixture expression, independent of the normal call syntax.
struct Marker(Expression);
impl QuerySyntaxServicePort<QueryCursor<'_>, GrammarFault> for Marker {
    fn expression(&self, input: &mut QueryCursor<'_>) -> Result<Expression, GrammarFault> {
        crate::ryo_ql_syntax::constants_test::read(input, |stream| '?'.void().parse_next(stream))?;
        Ok(self.0.clone())
    }
}

#[test]
fn line_reader_uses_the_selected_expression_grammar() {
    let fixture = crate::cases_test::parser()
        .read(crate::cases_test::ROOT.into())
        .expect("fixture");
    let expected = &fixture.steps[0].expression;
    let reader = crate::program_line::factory::new(
        Marker(expected.clone()),
        crate::query_tokens::factory::new(Off),
        Off,
    );
    let mut cursor = QueryCursor::from("let replacement=?; next");
    let ProgramLine::Step(step) = reader.line(&mut cursor).expect("marker accepted") else {
        panic!("unexpected line")
    };
    assert_eq!(&step.expression, expected);
    assert_eq!(&<&str>::from(cursor), &" next");
}

fn check(service: &impl for<'i> ProgramLineServicePort<QueryCursor<'i>, GrammarFault>) {
    let mut source = QueryCursor::from("let a=rows(); tail");
    let _parsed = service.line(&mut source).expect("accepted");
    assert_eq!(<&str>::from(source), " tail");
    assert!(matches!(
        service.line(&mut QueryCursor::from("let =;")),
        Err(GrammarFault::Backtrack)
    ));
}
#[test]
fn selected_service_contract() {
    check(&super::factory::new(
        crate::query_syntax::factory::new(crate::query_tokens::factory::new(Off), Off),
        crate::query_tokens::factory::new(Off),
        Off,
    ));
}
