//! Unit tests for the `rendering` service.

use super::interface::Rendering as _;
use super::service::RenderingService;
use super::types::RenderRole;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::syntax_files::with_file;
use ruff_python_ast::AnyNodeRef;
use ryo_language::NameText;

type Input = (&'static str, RenderRole);
type Value = Option<&'static str>;
type Failure = ();

/// Case rows checking parenthesization and rendering for expression roles.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("attribute_receiver_renders_the_nested_tuple_as_one_expression"),
        word: Word::Succeeds,
        input: || ("(obj.items[0],other)\n", RenderRole::AttributeReceiver),
        expect: Expect::Value(Some("(obj.items[0], other)")),
    },
    Case {
        name: CaseName("attribute_receiver_refuses_unproven_binary_expression"),
        word: Word::Succeeds,
        input: || ("a + 1\n", RenderRole::AttributeReceiver),
        expect: Expect::Value(None),
    },
    Case {
        name: CaseName("attribute_receiver_keeps_plain_name"),
        word: Word::Succeeds,
        input: || ("value\n", RenderRole::AttributeReceiver),
        expect: Expect::Value(Some("value")),
    },
];

/// Renders the first expression node of `source` in `role` via `RenderingService`.
fn subject((source, role): Input) -> Value {
    let mut rendered: Option<String> = None;
    with_file(source, &mut |syntax| {
        let expr = syntax.nodes.iter().find_map(|node| {
            if let AnyNodeRef::StmtExpr(stmt) = *node {
                Some(stmt.value.as_ref().into())
            } else {
                None
            }
        });
        rendered = expr
            .and_then(|expr_ref| {
                RenderingService::new(
                    crate::fixtures::contracts::spelling(),
                    crate::fixtures::contract::QuietKit,
                )
                .render(expr_ref, role, NameText::from(source))
            })
            .map(|value| value.0);
    });
    rendered.map(|text| -> &'static str { Box::leak(text.into_boxed_str()) })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
