//! Implementation of `NumberedFields`: delegates operator/returning/holding rules over sibling slices.

use super::interface::NumberedFields;
use crate::domain::field_holding::interface::FieldHolding as _;
use crate::domain::field_holding::service::FieldHoldingService;
use crate::domain::field_placing::interface::FieldPlacing as _;
use crate::domain::field_placing::service::FieldPlacingService;
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field, Returning};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// Stateless service implementing `NumberedFields`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NumberedFieldsService;

impl NumberedFields for NumberedFieldsService {
    fn field_of_child(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Field {
        let Some(&child) = family.kinds.get(at.0) else {
            return Field::None;
        };
        match child {
            Kind::Token(_) if FieldPlacingService.operator_of(family) == Some(at) => {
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
            Kind::Node(_) => FieldHoldingService.held(family, at, family.holder, child),
        }
    }
}
