//! A generic written call preserves the order of its key list.
use super::interface::DeclarationGrammar as _;
use crate::query_syntax::interface::QueryExpressions;
use crate::{
    ArgumentValue as Argument, Expression, ProgramLineService, QuerySyntaxService,
    QueryTokensService, Syntax as _,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use winnow::error::{ContextError, ErrMode};
use winnow::stream::LocatingSlice;
use winnow::{ModalResult, Parser as _};

#[test]
fn ordered_dfs_uses_generic_call_and_key_list_grammar() {
    let program = crate::cases::parser().read("let walks = ordered-dfs(from=roots,root=root,edges=edges,source=source,destination=destination,order=position,edge=base,keys=[context,\"file\"],output=visit); emit walks subject file key(base,visit);".into()).expect("original grammar accepts this input");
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
    let row = (|cursor: &mut LocatingSlice<&str>| {
        ProgramLineService::new(
            QuerySyntaxService::new(QueryTokensService::new(Off), Off),
            QueryTokensService::new(Off),
            Off,
        )
        .step_line(cursor)
    })
    .parse(LocatingSlice::new(text))
    .expect("valid step");
    assert_eq!(row.name.0.to_string(), "rows");
    assert_eq!(row.span, crate::cases::span(0, text.len()));
}

#[test]
fn emit_requires_a_key_and_preserves_column_order() {
    let kit = Recorder::default();
    let reader = ProgramLineService::new(
        QuerySyntaxService::new(QueryTokensService::new(kit.clone()), kit.clone()),
        QueryTokensService::new(kit.clone()),
        kit.clone(),
    );
    let emit = reader
        .emit_line(&mut LocatingSlice::new(
            "emit hits subject file key(path, span);",
        ))
        .expect("ordered keys");
    assert_eq!(
        emit.key.iter().map(AsRef::as_ref).collect::<Vec<&str>>(),
        ["path", "span"]
    );
    assert!(matches!(
        reader.emit_line(&mut LocatingSlice::new("emit hits subject file key();")),
        Err(ErrMode::Backtrack(_))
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
impl QueryExpressions<LocatingSlice<&str>, ErrMode<ContextError>> for Marker {
    fn expression(&self, input: &mut LocatingSlice<&str>) -> ModalResult<Expression> {
        '?'.void().parse_next(input)?;
        Ok(self.0.clone())
    }
}

#[test]
fn line_reader_uses_the_selected_expression_grammar() {
    let fixture = crate::cases::parser()
        .read(crate::cases::ROOT.into())
        .expect("fixture");
    let expected = &fixture.steps[0].expression;
    let reader =
        ProgramLineService::new(Marker(expected.clone()), QueryTokensService::new(Off), Off);
    let mut cursor = LocatingSlice::new("let replacement=?; next");
    let step = reader.step_line(&mut cursor).expect("marker accepted");
    assert_eq!(&step.expression, expected);
    assert_eq!(cursor.as_ref(), &" next");
}
