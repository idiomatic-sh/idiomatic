//! Unit cases for `FieldHoldingService`.
use super::interface::FieldHoldingServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fields::types::ClauseStart;
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, FieldStart, Ordinal};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use ryo_language::Offset;

/// Scenarios exercising `FieldHoldingService::held`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Generic parameter with both a constraint and a default.
    Parameter(ChildIndex),
    /// Program body child gets `Field::Body`.
    ProgramBody,
    /// Binary expression second operand gets `Field::Right`.
    BinaryRight,
}

type Input = Scenario;
type Value = Field;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("type_parameter_name"),
        word: Word::Succeeds,
        input: || Scenario::Parameter(ChildIndex(0)),
        expect: Expect::Value(Field::Name),
    },
    Case {
        name: CaseName("type_parameter_constraint"),
        word: Word::Succeeds,
        input: || Scenario::Parameter(ChildIndex(2)),
        expect: Expect::Value(Field::Constraint),
    },
    Case {
        name: CaseName("type_parameter_default"),
        word: Word::Succeeds,
        input: || Scenario::Parameter(ChildIndex(4)),
        expect: Expect::Value(Field::Default),
    },
    Case {
        name: CaseName("program_child_gets_body_role"),
        word: Word::Succeeds,
        input: || Scenario::ProgramBody,
        expect: Expect::Value(Field::Body),
    },
    Case {
        name: CaseName("binary_expression_second_node_gets_right_role"),
        word: Word::Succeeds,
        input: || Scenario::BinaryRight,
        expect: Expect::Value(Field::Right),
    },
];

fn subject(service: &impl FieldHoldingServicePort, scenario: Scenario) -> Field {
    match scenario {
        Scenario::Parameter(at) => {
            let kinds = [
                Kind::Node(Node::Identifier),
                Kind::Token(Token::Keyword),
                Kind::Node(Node::TSTypeReference),
                Kind::Token(Token::Punctuator),
                Kind::Node(Node::TSTypeReference),
            ];
            let starts = [0_u32, 2, 10, 12, 14].map(Offset::from);
            let ends = [1_u32, 9, 11, 13, 15].map(Offset::from);
            let family = ChildFamily {
                clauses: [
                    ClauseStart::At(FieldStart {
                        start: 10.into(),
                        field: Field::Constraint,
                    }),
                    ClauseStart::At(FieldStart {
                        start: 14.into(),
                        field: Field::Default,
                    }),
                    ClauseStart::Omitted,
                ],
                holder: Node::TSTypeParameter,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("T extends V = W"),
            };
            service.held(&family, at, family.holder, kinds[at.0])
        }

        Scenario::ProgramBody => {
            let kinds = [Kind::Node(Node::ExpressionStatement)];
            let starts = [Offset::from(0_u32)];
            let ends = [Offset::from(1_u32)];
            let family = ChildFamily {
                clauses: [ClauseStart::Omitted; 3],
                holder: Node::Program,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("x"),
            };
            service.held(&family, ChildIndex(0), Node::Program, kinds[0])
        }
        Scenario::BinaryRight => {
            let kinds = [Kind::Node(Node::Identifier), Kind::Node(Node::Literal)];
            let starts = [Offset::from(0_u32), Offset::from(4_u32)];
            let ends = [Offset::from(1_u32), Offset::from(5_u32)];
            let family = ChildFamily {
                clauses: [ClauseStart::Omitted; 3],
                holder: Node::BinaryExpression,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("a + 1"),
            };
            service.held(&family, ChildIndex(1), Node::BinaryExpression, kinds[1])
        }
    }
}

#[test]
fn succeeds() {
    let placing = crate::domain::field_placing::factory::new(QuietKit);
    check(&super::factory::new(QuietKit, placing.clone()));
    let service = super::factory::new(QuietKit, placing);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Verify the worker's classification against explicit grammar roles.
fn check(service: &impl FieldHoldingServicePort) {
    assert_eq!(
        service.positional(Node::BinaryExpression, Ordinal(1)),
        Field::Right
    );
    assert_eq!(service.positional(Node::Program, Ordinal(2)), Field::Body);
    let kinds = [
        Kind::Node(Node::Identifier),
        Kind::Token(Token::Punctuator),
        Kind::Node(Node::TSTypeReference),
    ];
    let family = ChildFamily {
        clauses: [
            ClauseStart::At(FieldStart {
                start: 2.into(),
                field: Field::Default,
            }),
            ClauseStart::Omitted,
            ClauseStart::Omitted,
        ],
        holder: Node::TSTypeParameter,
        kinds: &kinds,
        starts: &[0_u32, 1, 2].map(Offset::from),
        ends: &[1_u32, 2, 3].map(Offset::from),
        source: NameText::from("T=V"),
    };
    assert_eq!(
        service.type_parameter(&family, ChildIndex(2)),
        Field::Default
    );
    assert_eq!(
        service.held(&family, ChildIndex(0), Node::TSTypeParameter, kinds[0]),
        Field::Name
    );
}
