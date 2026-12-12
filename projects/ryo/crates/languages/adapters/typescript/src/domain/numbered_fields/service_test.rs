//! Unit cases for `NumberedFieldsService`.

use super::interface::NumberedFields as _;
use super::service::NumberedFieldsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Offset};

/// Scenarios exercising `NumberedFieldsService::field_of_child`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Binary expression assigns `Left`, `Operator`, `Right`.
    BinaryExpr,
    /// Return type annotation on function declaration gets `ReturnType`.
    ReturnTypeAnnotation,
}

type Input = Scenario;
type Value = Field;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binary_operator_token_gets_operator_field"),
        word: Word::Succeeds,
        input: || Scenario::BinaryExpr,
        expect: Expect::Value(Field::Operator),
    },
    Case {
        name: CaseName("function_type_annotation_gets_return_type"),
        word: Word::Succeeds,
        input: || Scenario::ReturnTypeAnnotation,
        expect: Expect::Value(Field::ReturnType),
    },
];

fn subject(scenario: Scenario) -> Field {
    match scenario {
        Scenario::BinaryExpr => {
            let kinds = [
                Kind::Node(Node::Identifier),
                Kind::Token(Token::Punctuator),
                Kind::Node(Node::Literal),
            ];
            let starts = [
                Offset::from(0_u32),
                Offset::from(2_u32),
                Offset::from(4_u32),
            ];
            let ends = [
                Offset::from(1_u32),
                Offset::from(3_u32),
                Offset::from(5_u32),
            ];
            let family = ChildFamily {
                holder: Node::BinaryExpression,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("a + 1"),
            };
            NumberedFieldsService::new(&crate::fixtures::contract::QuietKit)
                .field_of_child(&family, ChildIndex(1))
        }
        Scenario::ReturnTypeAnnotation => {
            let kinds = [Kind::Node(Node::TSTypeAnnotation)];
            let starts = [Offset::from(0_u32)];
            let ends = [Offset::from(8_u32)];
            let family = ChildFamily {
                holder: Node::FunctionDeclaration,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from(": number"),
            };
            NumberedFieldsService::new(&crate::fixtures::contract::QuietKit)
                .field_of_child(&family, ChildIndex(0))
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
