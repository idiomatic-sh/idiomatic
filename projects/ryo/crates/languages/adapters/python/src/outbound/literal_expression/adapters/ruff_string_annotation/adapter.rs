//! Call the pinned Ruff string-annotation parser without retaining its AST.
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use crate::outbound::literal_expression::interface::LiteralExpressionPort;

/// The parser used by the Python relation's static composition.
pub(crate) struct LiteralExpressionRuffStringAnnotationAdapter;

impl LiteralExpressionPort for LiteralExpressionRuffStringAnnotationAdapter {
    fn parse(&self, carrier: CarrierInput<'_>, dialect: LiteralDialect) -> LiteralParseOutcome {
        match dialect {
            LiteralDialect::PythonStringAnnotation => {}
        }
        let Ok(parsed) = ruff_python_parser::parse_expression(carrier.0) else {
            return LiteralParseOutcome::Unavailable;
        };
        let ruff_python_ast::Expr::StringLiteral(literal) = parsed.expr() else {
            return LiteralParseOutcome::Unavailable;
        };
        if ruff_python_parser::typing::parse_type_annotation(literal, carrier.0).is_ok() {
            LiteralParseOutcome::Parsed
        } else {
            LiteralParseOutcome::Malformed
        }
    }

    fn parse_in_place(
        &self,
        literal: &ruff_python_ast::ExprStringLiteral,
        source: ryo_language::NameText<'_>,
    ) -> LiteralParseOutcome {
        if ruff_python_parser::typing::parse_type_annotation(literal, <&str>::from(source)).is_ok()
        {
            LiteralParseOutcome::Parsed
        } else {
            LiteralParseOutcome::Malformed
        }
    }
}
