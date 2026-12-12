//! Implementation of `NumberedFields`: delegates operator/returning/holding rules over sibling slices.

use super::interface::NumberedFields;
use crate::domain::field_holding::interface::FieldHolding as _;
use crate::domain::field_holding::service::FieldHoldingService;
use crate::domain::field_placing::interface::{FieldPlacing as _, FindOperators as _};
use crate::domain::field_placing::service::FieldPlacingService;
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, Returning};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// Computes field roles using the numbered writer's worker kit.
#[derive(Debug)]
pub(crate) struct NumberedFieldsService<'i, I> {
    /// Instruments selected by the provider.
    instruments: &'i I,
}
impl<'i, I> NumberedFieldsService<'i, I> {
    /// Borrow the instrument kit for the field pass.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> NumberedFields for NumberedFieldsService<'_, I> {
    fn invocation(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NumberedFieldsService.invocation)
            )));
        let field = FieldPlacingService.placed_nth(family, at, &[Field::Callee, Field::Arguments]);
        self.instruments.leave(start, &[]);
        field
    }

    fn field_of_child(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let Some(&child) = family.kinds.get(at.0) else {
            return Field::None;
        };
        match child {
            Kind::Token(_)
                if FieldPlacingService
                    .operators(self.instruments)
                    .operator_of(family)
                    == Some(at) =>
            {
                Field::Operator
            }
            Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => Field::None,
            Kind::Node(Node::Decorator) => Field::Decorators,
            Kind::Node(Node::TSTypeAnnotation)
                if FieldPlacingService.returning(family.holder) == Returning::Returns =>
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
            Kind::Node(_) => {
                FieldHoldingService::new(self.instruments).held(family, at, family.holder, child)
            }
        }
    }
}
