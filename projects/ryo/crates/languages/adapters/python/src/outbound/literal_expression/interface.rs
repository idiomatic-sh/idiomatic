//! The static parser port; parser-library types never enter the domain cache.
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use ruff_python_ast::ExprStringLiteral;
use ryo_language::NameText;

/// Parse a reconstructed carrier and discard all temporary syntax trees.
pub(crate) trait LiteralExpressionOutboundPort: Send + Sync + 'static {
    /// The input preserves complete original token spellings inside grouping parentheses.
    fn parse(&self, carrier: CarrierInput<'_>, dialect: LiteralDialect) -> LiteralParseOutcome;

    /// Parses an existing string-literal AST node directly in place against `source`.
    fn parse_in_place(
        &self,
        literal: &ExprStringLiteral,
        source: NameText<'_>,
    ) -> LiteralParseOutcome;
}
