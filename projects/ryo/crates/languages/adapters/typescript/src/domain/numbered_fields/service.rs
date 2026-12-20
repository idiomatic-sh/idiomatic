//! Implementation of `NumberedFieldsServicePort`: delegates operator/returning/holding rules over sibling slices.
use super::interface::NumberedFieldsServicePort;
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::field_placing::interface::FieldPlacingServicePort;
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, Returning};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::Instruments;
use ryo_language::PointName;

/// Classifies fields for a single worker.
#[derive(Clone, Debug)]
pub(super) struct NumberedFieldsService<I, P, H> {
    /// Recorder owned by the worker.
    instruments: I,
    /// Placement of siblings and markers.
    placing: P,
    /// Roles for compound holders.
    holding: H,
}
impl<I, P, H> NumberedFieldsService<I, P, H>
where
    I: Instruments,
    P: FieldPlacingServicePort<Instruments = I>,
    H: FieldHoldingServicePort<Instruments = I>,
{
    /// Bind the worker dependencies.
    pub(super) const fn new(instruments: I, placing: P, holding: H) -> Self {
        Self {
            instruments,
            placing,
            holding,
        }
    }
}
impl<I, P, H> NumberedFieldsServicePort for NumberedFieldsService<I, P, H>
where
    I: Instruments,
    P: FieldPlacingServicePort<Instruments = I>,
    H: FieldHoldingServicePort<Instruments = I>,
{
    type Instruments = I;
    fn invocation(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let start = self.instruments.enter(PointName::from(concat!(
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
                if self.placing.operator_of(family)
                    == crate::domain::field_placing::types::OperatorChild::Present(at) =>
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
