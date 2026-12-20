//! Unit tests for the `string_literals` domain service.
use super::interface::StringLiteralsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::script;
use ryo_language::FileId;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::types::ByteSlice;

/// Scenarios exercising `StringLiteralsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Locates the `Token::String` child inside a `Node::Literal`.
    LiteralString,
}

/// Case table for `string_literals`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("finds_string_token_inside_literal_node"),
    word: Word::Succeeds,
    input: || Scenario::LiteralString,
    expect: Expect::Value("string"),
}];

/// Runs one `string_literals` test scenario.
fn subject(service: &impl StringLiteralsServicePort, scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::LiteralString => {
            let piece = crate::scripted_tree!(SourceFile {
                Literal { String("\"hello\"") }
            });
            let (elements, _symbols, text) = script::table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ryo_language::author::concepts::element_reads::factory::new(QuietKit)
                .positions(&elements)
                .find(|at| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at)
                        == Kind::Node(Node::Literal)
                })
                .and_then(|at| Option::from(service.string_token(&tree, at)))
                .is_some_and(|tok| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, tok)
                        == Kind::Token(Token::String)
                });
            if found { "string" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    let service = crate::fixtures::contracts::string_literals(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
fn check(service: &impl StringLiteralsServicePort) {
    assert_eq!(subject(service, Scenario::LiteralString), "string");
}
