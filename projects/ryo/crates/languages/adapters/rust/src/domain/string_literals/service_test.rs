//! Unit tests for the `string_literals` domain service.

use super::interface::StringLiterals as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{ByteSlice, ElementReads as _, ElementReadsService, FileId, Tree};

/// Scenarios exercising `StringLiterals`.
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
fn subject(scenario: Scenario) -> &'static str {
    let syntax = crate::rust_syntax(crate::fixtures::contract::QuietKit);
    match scenario {
        Scenario::LiteralString => {
            let piece = crate::scripted_tree!(SourceFile {
                Literal { String("\"hello\"") }
            });
            let (elements, _symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ElementReadsService
                .positions(&elements)
                .find(|at| syntax.kind(&tree, *at) == Kind::Node(Node::Literal))
                .and_then(|at| {
                    crate::build_walk(crate::fixtures::contract::QuietKit)
                        .ports
                        .files
                        .writers
                        .string_literals
                        .string_token(&tree, at)
                })
                .is_some_and(|tok| syntax.kind(&tree, tok) == Kind::Token(Token::String));
            if found { "string" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
