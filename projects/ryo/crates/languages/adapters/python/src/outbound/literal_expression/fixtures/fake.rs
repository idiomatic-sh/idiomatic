//! Single-quoted annotations with one subscript.
use super::super::interface::LiteralExpressionOutboundPort;
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use ruff_python_ast::ExprStringLiteral;
use ryo_language::NameText;
/// Single-quoted annotations with one subscript.
pub(crate) struct LiteralExpressionFake;

impl LiteralExpressionOutboundPort for LiteralExpressionFake {
    fn parse(
        &self,
        carrier: CarrierInput<'_>,
        LiteralDialect::PythonStringAnnotation: LiteralDialect,
    ) -> LiteralParseOutcome {
        let Some(text) = carrier
            .0
            .strip_prefix('\'')
            .and_then(|value| value.strip_suffix('\''))
        else {
            return LiteralParseOutcome::Unavailable;
        };
        if text.trim().is_empty() || text.contains('[') && !text.ends_with(']') {
            LiteralParseOutcome::Malformed
        } else {
            LiteralParseOutcome::Parsed
        }
    }

    fn parse_in_place(
        &self,
        literal: &ExprStringLiteral,
        source: NameText<'_>,
    ) -> LiteralParseOutcome {
        let Some(token) = <&str>::from(source)
            .get(usize::from(literal.range.start())..usize::from(literal.range.end()))
        else {
            return LiteralParseOutcome::Unavailable;
        };
        self.parse(CarrierInput(token), LiteralDialect::PythonStringAnnotation)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
