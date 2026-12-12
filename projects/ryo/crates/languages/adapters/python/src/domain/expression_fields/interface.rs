//! The `expression_fields` concept's interface.

use crate::domain::labels::types::Field;
use crate::domain::node::types::ChildField;
use ruff_python_ast::{AnyNodeRef, Expr};

/// The `expression_fields` concept interface.
pub(crate) trait ExpressionFields {
    /// A writer borrowing the current parser worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: ProjectExpressions;
    /// Borrow this worker's instruments for expression projections.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Adds a child and the field it fills.
    fn put<'t>(
        &self,
        out: &mut Vec<ChildField<'t>>,
        field: Field,
        child: impl Into<AnyNodeRef<'t>>,
    );

    /// Adds every expression of a list under one field.
    fn each<'t>(&self, out: &mut Vec<ChildField<'t>>, field: Field, expressions: &'t [Expr]);

    /// Adds an expression that may be absent.
    fn maybe<'t>(&self, out: &mut Vec<ChildField<'t>>, field: Field, expression: Option<&'t Expr>);
}

/// Place expression children in syntax order using the parser worker's kit.
pub(crate) trait ProjectExpressions {
    /// Place the receiver and the attribute name of a member expression.
    fn attribute_fields<'t>(
        &self,
        expression: &'t ruff_python_ast::ExprAttribute,
        out: &mut Vec<ChildField<'t>>,
    );

    /// Adds the children of an expression, a string or a pattern to `out`, each with the field it fills.
    fn expression_child_fields<'t>(&self, node: AnyNodeRef<'t>, out: &mut Vec<ChildField<'t>>);
}
