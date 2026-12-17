//! Bind the original Gherkin examples to the public parser and checker.
use super::super::Behavior;
use cucumber::{given, then, when};
use instrumentation::Off;
use ryo_ryoql::check::{interface::CheckServicePort as _, types::QueryRequest};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::errors::QueryBundleError;
/// Resolve a named legacy fixture into the query it originally supplied.
#[given(expr = "the typecheck input {string}")]
fn input(world: &mut Behavior, name: String) -> Result<(), String> {
    let source = match name.into_boxed_str().as_ref() {
        "valid" => {
            r#"let functions = select * from "function"; emit functions subject "file" key("span");"#
        }
        "unknown_relation" => {
            r#"let functions = select * from "nothing"; emit functions subject file key(file);"#
        }
        other => return Err(format!("unrecognised typecheck case {other}")),
    };
    source.clone_into(&mut world.source);
    Ok(())
}

/// Parse, link and summarize the retained query.
#[when("typecheck runs")]
fn run(world: &mut Behavior) -> Result<(), QueryBundleError> {
    let checker = crate::support::syntax::builder::checker(Off);
    let text = QueryView::from(world.source.as_str()).try_into()?;
    let result = checker.check(QueryRequest {
        text,
        named: vec![],
        hosted: vec![],
        observations: vec![],
    });
    world.answer = result.map_or_else(
        |error| error.to_string(),
        |query| {
            format!(
                "reads {} relations",
                checker.summary(&query).relations.len()
            )
        },
    );
    Ok(())
}

/// Compare the actual public answer to the authenticated feature row.
#[then(expr = "typecheck answers {string}")]
fn answer(world: &mut Behavior, expected: String) {
    assert_eq!(
        world.answer.as_str(),
        expected.into_boxed_str().as_ref(),
        "public typecheck answer changed"
    );
}
