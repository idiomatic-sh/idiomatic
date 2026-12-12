//! Bind syntactic literal validity independently of embedded AST publication.

use super::constants::PYTHON_STRING_ANNOTATION;
use crate::domain::literal_expression_parsing::constants::CARRIER_OPEN;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsing as _;
use crate::domain::literal_expression_parsing::service::INCOMPLETE;
use crate::domain::literal_expression_parsing::service::LiteralExpressionParsingService;
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::raw_format::interface::RawFormat as _;
use crate::domain::raw_format::service::RawFormatService;

use crate::domain::model::types::TextBuffer;

use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;

use crate::domain::raw_format::types::RawFormatToken;
use crate::domain::syntax::types::Kind;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;

/// Fills `literal-expression-parse` rows through an injected `LiteralExpressionPort`.
pub(crate) struct LiteralExpressionReader<'p, L> {
    /// Injected string-annotation parser port.
    pub(crate) port: &'p L,
}

impl<L> LiteralExpressionReader<'_, L>
where
    L: LiteralExpressionPort,
{
    /// Evaluates whether the string literal at `node` parses as a Python type annotation expression.
    fn parsed_as_annotation(
        &self,
        file: &SyntaxFile<'_>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<ryo_language::Position>,
        carrier: &mut TextBuffer,
    ) -> LiteralParseOutcome {
        LiteralFactsService.string_tokens(file, node, tokens);
        if tokens.is_empty()
            || tokens.iter().any(|token| {
                let spelling = match ryo_language::TreeText::decoded_of(file.table, *token) {
                    ryo_language::TokenText::Decoded(text) => text,
                    ryo_language::TokenText::AsWritten => NodeService.written(file, *token),
                };
                RawFormatService
                    .body(RawFormatToken(<&str>::from(spelling)))
                    .is_none()
            })
        {
            return LiteralParseOutcome::Unavailable;
        }
        if file.completeness.syntax != ryo_language::SyntaxCompleteness::Incomplete
            && let AnyNodeRef::ExprStringLiteral(literal) = node
            && <&str>::from(file.text)
                .get(literal.range().start().to_usize()..literal.range().end().to_usize())
                .is_some()
        {
            return self.port.parse_in_place(literal, file.text);
        }
        carrier.0.clear();
        carrier.0.push_str(CARRIER_OPEN);
        for token in tokens.iter() {
            carrier.0.push_str(<&str>::from(
                match ryo_language::TreeText::decoded_of(file.table, *token) {
                    ryo_language::TokenText::Decoded(text) => text,
                    ryo_language::TokenText::AsWritten => NodeService.written(file, *token),
                },
            ));
            carrier.0.push('\n');
        }
        carrier.0.push(')');
        self.port.parse(
            CarrierInput(&carrier.0),
            LiteralDialect::PythonStringAnnotation,
        )
    }

    /// Writes `literal-expression-parse` rows for `file` into `rows`.
    pub(crate) fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralExpressionParseRow>,
    ) {
        let syntax = file.syntax;
        let memo = &mut file.model.words.get_mut().fixed;
        let carrier = &mut file.buffers.text;
        let tokens = &mut file.buffers.positions;
        tokens.clear();
        let mut whole =
            if syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
                ryo_language::SyntaxCompleteness::Incomplete
            } else {
                syntax.completeness.lexical
            };
        for Numbered { id, node } in
            NodeService.semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
        {
            if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
                continue;
            }
            let outcome = self.parsed_as_annotation(&syntax, node, tokens, carrier);
            if outcome == LiteralParseOutcome::Unavailable {
                whole = ryo_language::SyntaxCompleteness::Incomplete;
            }
            rows.write(ryo_language::LiteralExpressionParseRow {
                id: NodeService.node_cell(&syntax, id),
                dialect: ModelNamesService.fixed_word(
                    words,
                    memo,
                    ryo_language::NameText::from(PYTHON_STRING_ANNOTATION),
                ),
                outcome: ModelNamesService.fixed_word(
                    words,
                    memo,
                    LiteralExpressionParsingService.outcome_name(outcome),
                ),
                file: syntax.file,
                span: NodeService.span_at(&syntax, id),
            });
        }
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(INCOMPLETE),
                ryo_language::Missing::Any,
            );
        }
    }
}
