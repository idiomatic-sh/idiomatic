//! A generic written call preserves the order of its key list.
use crate::{ArgumentValue as Argument, Expression, Syntax as _};

#[test]
fn ordered_dfs_uses_generic_call_and_key_list_grammar() {
    let program = crate::cases::parser().read("let walks = ordered-dfs(from=roots,root=root,edges=edges,source=source,destination=destination,order=position,edge=base,keys=[context,\"file\"],output=visit); emit walks subject file key(base,visit);".into()).expect("original grammar accepts this input");
    assert_eq!(program.steps.len(), 1);
    let Expression::Call(call) = &program.steps[0].expression else {
        panic!("DFS is a generic call");
    };
    assert_eq!(crate::program::service::spelling(&call.name), "ordered-dfs");
    let keys = &call
        .arguments
        .iter()
        .find(|argument| crate::program::service::spelling(&argument.name) == "keys")
        .unwrap()
        .value;
    assert!(matches!(keys,Argument::List(values) if values.len()==2));
}

#[test]
fn step_line_reports_the_original_span_and_emits_the_written_name() {
    use winnow::{Parser as _, stream::LocatingSlice};
    let text = "let rows=project(from=items);";
    let row = super::service::step_line
        .parse(LocatingSlice::new(text))
        .expect("valid step");
    assert_eq!(row.name.0.to_string(), "rows");
    assert_eq!(row.span, crate::cases::span(0, text.len()));
}
