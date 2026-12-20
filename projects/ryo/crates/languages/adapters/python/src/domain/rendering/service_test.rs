//! Unit tests for the `rendering` service.
use super::interface::RenderingServicePort;
use super::types::{RenderMatch, RenderRole, RenderedText};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures as syntax_files;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use ruff_python_ast::{AnyNodeRef, PySourceType};
use ruff_python_parser::ParseOptions;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::RenderContext;
use ryo_language::RenderOutcome;
use ryo_language::RenderRequest;
use ryo_language::TextBytes;
use ryo_language::TreesServicePort as FileTrees;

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
    syntax_files::with_file(source, &mut |syntax| {
        let expr = syntax.nodes.iter().find_map(|node| {
            if let AnyNodeRef::StmtExpr(stmt) = *node {
                Some(stmt.value.as_ref().into())
            } else {
                None
            }
        });
        rendered = expr
            .and_then(|expr_ref| {
                Option::<RenderedText>::from(
                    super::factory::new(crate::fixtures::contracts::spelling(), QuietKit).render(
                        expr_ref,
                        role,
                        NameText::from(source),
                    ),
                )
            })
            .map(|value| value.0);
    });
    rendered.map(|text| -> &'static str { Box::leak(text.into_boxed_str()) })
}

/// Check the same parsed expression and its independently interned spelling.
fn check(service: &impl RenderingServicePort) {
    let source = "value\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let walked = SyntaxFixture::new(source, parsed.syntax(), table);
    let file = walked.file();
    let at = Position::from(2_u32);
    let expr = file
        .nodes
        .iter()
        .find_map(|node| node.as_expr_ref())
        .expect("expression");
    let expected = RenderMatch::Rendered(RenderedText("value".to_owned()));
    assert_eq!(service.target(expr), Flag::Lowered);
    assert_eq!(
        service.render(expr, RenderRole::AttributeReceiver, file.text),
        expected
    );
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let mut words = Dictionaries::layer(&dictionaries, &FrozenDictionary::default());
    let text = dictionaries.intern(&mut words, TextBytes::from(b"value".as_slice()));
    let expected_rendering = RenderOutcome::Rendered(text);
    let request = RenderRequest {
        node: at,
        context: &RenderContext::from("attribute-receiver".to_owned()),
    };
    assert_eq!(
        service.render_file(&file, &request, &mut words),
        expected_rendering
    );
}
#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contracts::spelling(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
