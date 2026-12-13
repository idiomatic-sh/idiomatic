//! Unit cases for `FieldHoldingService`.

use super::interface::FieldHolding as _;
use super::service::FieldHoldingService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::field_placing::interface::FieldPlacing;
use crate::domain::field_placing::service::FieldPlacingService;
use crate::domain::fields::types::{
    ChildFamily, ChildIndex, Field, KindRole, Marker, MarkerRole, Ordinal, Precedence, Returning,
    Setting, Sharing, Standing,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Offset};

/// Substitute only positional assignment, preserving the real marker and operator rules.
struct DefaultPlacement;
impl FieldPlacing for DefaultPlacement {
    fn setting(&self, child: Kind) -> Setting {
        FieldPlacingService.setting(child)
    }
    fn place(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Standing {
        FieldPlacingService.place(family, at)
    }
    fn placed_nth(&self, _family: &ChildFamily<'_>, _at: ChildIndex, _roles: &[Field]) -> Field {
        Field::Default
    }
    fn after(&self, family: &ChildFamily<'_>, at: ChildIndex, marker: Marker) -> Precedence {
        FieldPlacingService.after(family, at, marker)
    }
    fn count_before(&self, family: &ChildFamily<'_>, at: ChildIndex, marker: Marker) -> Ordinal {
        FieldPlacingService.count_before(family, at, marker)
    }
    fn sharing(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Sharing {
        FieldPlacingService.sharing(family, at)
    }
    fn nth(&self, roles: &[Field], ordinal: Ordinal) -> Field {
        FieldPlacingService.nth(roles, ordinal)
    }
    type Finder<'i, I: ryo_language::Instruments + 'i> =
        <FieldPlacingService as FieldPlacing>::Finder<'i, I>;
    fn operators<'i, I>(&self, instruments: &'i I) -> Self::Finder<'i, I>
    where
        I: ryo_language::Instruments,
    {
        FieldPlacingService.operators(instruments)
    }
    fn returning(&self, holder: Node) -> Returning {
        FieldPlacingService.returning(holder)
    }
    fn kinded(&self, node: Node, field: Field) -> KindRole {
        FieldPlacingService.kinded(node, field)
    }
    fn marked(&self, marker: Marker, field: Field) -> MarkerRole {
        FieldPlacingService.marked(marker, field)
    }
    fn by_kind(&self, child: Kind, kinds: &[KindRole], otherwise: Field) -> Field {
        FieldPlacingService.by_kind(child, kinds, otherwise)
    }
    fn by_marker(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        markers: &[MarkerRole],
        otherwise: Field,
    ) -> Field {
        FieldPlacingService.by_marker(family, at, markers, otherwise)
    }
}

/// Scenarios exercising `FieldHoldingService::held`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Generic parameter with both a constraint and a default.
    Parameter(ChildIndex),
    /// Program body child gets `Field::Body`.
    ProgramBody,
    /// Binary expression second operand gets `Field::Right`.
    BinaryRight,
    /// The linked placer chooses the field for the same binary expression.
    Override,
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
    Case {
        name: CaseName("uses_the_selected_placer"),
        word: Word::Succeeds,
        input: || Scenario::Override,
        expect: Expect::Value(Field::Default),
    },
];

fn subject(scenario: Scenario) -> Field {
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
                holder: Node::TSTypeParameter,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("T extends V = W"),
            };
            FieldHoldingService::new(crate::fixtures::contract::QuietKit, FieldPlacingService).held(
                &family,
                at,
                family.holder,
                kinds[at.0],
            )
        }

        Scenario::ProgramBody => {
            let kinds = [Kind::Node(Node::ExpressionStatement)];
            let starts = [Offset::from(0_u32)];
            let ends = [Offset::from(1_u32)];
            let family = ChildFamily {
                holder: Node::Program,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("x"),
            };
            FieldHoldingService::new(crate::fixtures::contract::QuietKit, FieldPlacingService).held(
                &family,
                ChildIndex(0),
                Node::Program,
                kinds[0],
            )
        }
        Scenario::BinaryRight | Scenario::Override => {
            let kinds = [Kind::Node(Node::Identifier), Kind::Node(Node::Literal)];
            let starts = [Offset::from(0_u32), Offset::from(4_u32)];
            let ends = [Offset::from(1_u32), Offset::from(5_u32)];
            let family = ChildFamily {
                holder: Node::BinaryExpression,
                kinds: &kinds,
                starts: &starts,
                ends: &ends,
                source: NameText::from("a + 1"),
            };
            if matches!(scenario, Scenario::Override) {
                return FieldHoldingService::new(
                    crate::fixtures::contract::QuietKit,
                    DefaultPlacement,
                )
                .held(&family, ChildIndex(1), Node::BinaryExpression, kinds[1]);
            }
            FieldHoldingService::new(crate::fixtures::contract::QuietKit, FieldPlacingService).held(
                &family,
                ChildIndex(1),
                Node::BinaryExpression,
                kinds[1],
            )
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
