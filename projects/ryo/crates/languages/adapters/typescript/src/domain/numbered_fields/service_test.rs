//! Unit cases for `NumberedFieldsService`.
use super::interface::NumberedFieldsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fields::types::ClauseStart;
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use ryo_language::Offset;

/// Scenarios exercising `NumberedFieldsService::field_of_child`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Callee, type arguments, and positional arguments have different roles.
    GenericInvocation(Node, ChildIndex),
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
        name: CaseName("constructor_keeps_later_arguments"),
        word: Word::Succeeds,
        input: || Scenario::GenericInvocation(Node::NewExpression, ChildIndex(3)),
        expect: Expect::Value(Field::Arguments),
    },
    Case {
        name: CaseName("first_value_after_type_arguments_is_an_argument"),
        word: Word::Succeeds,
        input: || Scenario::GenericInvocation(Node::CallExpression, ChildIndex(2)),
        expect: Expect::Value(Field::Arguments),
    },
    Case {
        name: CaseName("constructor_type_arguments_are_held_aside"),
        word: Word::Succeeds,
        input: || Scenario::GenericInvocation(Node::NewExpression, ChildIndex(1)),
        expect: Expect::Value(Field::TypeArguments),
    },
    Case {
        name: CaseName("generic_call_starts_with_the_callee"),
        word: Word::Succeeds,
        input: || Scenario::GenericInvocation(Node::CallExpression, ChildIndex(0)),
        expect: Expect::Value(Field::Callee),
    },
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

fn subject(service: &impl NumberedFieldsServicePort, scenario: Scenario) -> Field {
    match scenario {
        Scenario::GenericInvocation(holder, at) => {
            let kinds = [
                Kind::Node(Node::Identifier),
                Kind::Node(Node::TSTypeParameterInstantiation),
                Kind::Node(Node::Identifier),
                Kind::Node(Node::Literal),
            ];
            let constructor = holder == Node::NewExpression;
            let base = if constructor { 4_u32 } else { 0_u32 };
            let starts = [0_u32, 1, 5, 7].map(|index| Offset::from(base.saturating_add(index)));
            let ends = [1_u32, 4, 6, 8].map(|index| Offset::from(base.saturating_add(index)));
            let family = ChildFamily {
                clauses: [ClauseStart::Omitted; 3],
                holder,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from(if constructor {
                    "new f<T>(x,1)"
                } else {
                    "f<T>(x,1)"
                }),
            };
            service.field_of_child(&family, at)
        }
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
                clauses: [ClauseStart::Omitted; 3],
                holder: Node::BinaryExpression,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("a + 1"),
            };
            service.field_of_child(&family, ChildIndex(1))
        }
        Scenario::ReturnTypeAnnotation => {
            let kinds = [Kind::Node(Node::TSTypeAnnotation)];
            let starts = [Offset::from(0_u32)];
            let ends = [Offset::from(8_u32)];
            let family = ChildFamily {
                clauses: [ClauseStart::Omitted; 3],
                holder: Node::FunctionDeclaration,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from(": number"),
            };
            service.field_of_child(&family, ChildIndex(0))
        }
    }
}

#[test]
fn succeeds() {
    let placing = crate::domain::field_placing::factory::new(QuietKit);
    let holding = crate::domain::field_holding::factory::new(QuietKit, placing.clone());
    check(&super::factory::new(
        QuietKit,
        placing.clone(),
        holding.clone(),
    ));
    let service = super::factory::new(QuietKit, placing, holding);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Verify the worker's classification against explicit grammar roles.
fn check(service: &impl NumberedFieldsServicePort) {
    let kinds = [Kind::Node(Node::Identifier), Kind::Node(Node::Literal)];
    let family = ChildFamily {
        clauses: [ClauseStart::Omitted; 3],
        holder: Node::CallExpression,
        kinds: &kinds,
        starts: &[0_u32, 2].map(Offset::from),
        ends: &[1_u32, 3].map(Offset::from),
        source: NameText::from("f(1)"),
    };
    assert_eq!(service.invocation(&family, ChildIndex(0)), Field::Callee);
    assert_eq!(
        service.field_of_child(&family, ChildIndex(1)),
        Field::Arguments
    );
}
