//! Implementation of `NumberedFields`: delegates operator/returning/holding rules over sibling slices.

use super::interface::NumberedFields;
use crate::domain::field_holding::interface::FieldHolding;
use crate::domain::field_placing::interface::{FieldPlacing, FindOperators as _};
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, Returning};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// Computes field roles using the numbered writer's worker kit.
#[derive(Debug)]
pub(crate) struct NumberedFieldsService<I, P, H> {
    /// Instruments selected by the provider.
    instruments: I,
    /// Places siblings by role and position.
    placing: P,
    /// Classifies compound holders.
    holding: H,
}
impl<I, P, H> NumberedFieldsService<I, P, H> {
    /// Bind the field pass once when linking the parser.
    pub(crate) const fn new(instruments: I, placing: P, holding: H) -> Self {
        Self {
            instruments,
            placing,
            holding,
        }
    }
}

impl<I: ryo_language::Instruments, P: FieldPlacing, H: FieldHolding> NumberedFields
    for NumberedFieldsService<I, P, H>
{
    fn invocation(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NumberedFieldsService.invocation)
            )));
        let field = self
            .placing
            .placed_nth(family, at, &[Field::Callee, Field::Arguments]);
        self.instruments.leave(start, &[]);
        field
    }

    fn field_of_child(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let Some(&child) = family.kinds.get(at.0) else {
            return Field::None;
        };
        match child {
            Kind::Token(_)
                if self
                    .placing
                    .operators(&self.instruments)
                    .operator_of(family)
                    == Some(at) =>
            {
                Field::Operator
            }
            Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => Field::None,
            Kind::Node(Node::Decorator) => Field::Decorators,
            Kind::Node(Node::TSTypeAnnotation)
                if self.placing.returning(family.holder) == Returning::Returns =>
            {
                Field::ReturnType
            }
            Kind::Node(Node::TSTypeAnnotation) => Field::TypeAnnotation,
            Kind::Node(Node::TSTypeParameterDeclaration) => Field::TypeParameters,
            Kind::Node(Node::TSTypeParameterInstantiation)
                if matches!(
                    family.holder,
                    Node::ClassDeclaration | Node::ClassExpression
                ) =>
            {
                Field::SuperTypeArguments
            }
            Kind::Node(Node::TSTypeParameterInstantiation) => Field::TypeArguments,
            Kind::Node(_)
                if matches!(family.holder, Node::CallExpression | Node::NewExpression) =>
            {
                self.invocation(family, at)
            }
            Kind::Node(_) => self.holding.held(family, at, family.holder, child),
        }
    }
}
