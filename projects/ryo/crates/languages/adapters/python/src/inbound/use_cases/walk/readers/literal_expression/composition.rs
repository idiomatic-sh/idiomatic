//! Bind syntactic literal validity independently of embedded AST publication.

use crate::domain::literal_expression_parsing::constants::CARRIER_OPEN;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsing as _;
use crate::domain::literal_expression_parsing::interface::WriteLiteralExpressionParsing as _;
use crate::domain::literal_expression_parsing::service::LiteralExpressionParsingService;
use crate::domain::literal_expression_parsing::types::LiteralParseWriter;
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralAnswer, LiteralDialect, LiteralParseOutcome,
};
use crate::domain::literal_facts::interface::WriteLiteralFacts;

use crate::domain::node::interface::NodeServicePort;

use crate::domain::raw_format::interface::RawFormat as _;
use crate::domain::raw_format::service::RawFormatService;
use crate::domain::relations::types::PythonFile;

use crate::domain::model::types::TextBuffer;

use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;

use crate::domain::raw_format::types::RawFormatToken;
use crate::domain::syntax::types::Kind;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;

/// Fills `literal-expression-parse` rows through an injected `LiteralExpressionPort`.
pub(crate) struct LiteralExpressionReader<'p, L, I, G, T> {
    /// Selected syntax reader.
    pub(crate) nodes: &'p G,
    /// Source string projection.
    pub(crate) literals: &'p T,

    /// Whole-file writer for the streamed parse outcomes.
    writer: LiteralParseWriter<'p, I>,
    /// Injected string-annotation parser port.
    port: &'p L,
}

impl<'p, L, I: ryo_language::Instruments, G: NodeServicePort, T: WriteLiteralFacts>
    LiteralExpressionReader<'p, L, I, G, T>
where
    L: LiteralExpressionPort,
{
    /// Bind the injected grammar and worker for one requested relation.
    pub(crate) fn new(port: &'p L, instruments: &'p I, nodes: &'p G, literals: &'p T) -> Self {
        Self {
            nodes,
            literals,
            port,
            writer: LiteralExpressionParsingService.writer(instruments),
        }
    }

    /// Evaluates whether the string literal at `node` parses as a Python type annotation expression.
    fn parsed_as_annotation(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<ryo_language::Position>,
        carrier: &mut TextBuffer,
    ) -> LiteralParseOutcome {
        self.literals.string_tokens(file, node, tokens);
        if tokens.is_empty()
            || tokens.iter().any(|token| {
                let spelling = match ryo_language::TreeText::decoded_of(file.table, *token) {
                    ryo_language::TokenText::Decoded(text) => text,
                    ryo_language::TokenText::AsWritten => self.nodes.written(file, *token),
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
                    ryo_language::TokenText::AsWritten => self.nodes.written(file, *token),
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
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
            impl NodeServicePort,
        >,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralExpressionParseRow>,
    ) {
        let syntax = file.syntax;
        let memo = &mut file.model.words.get_mut().fixed;
        let carrier = &mut file.buffers.text;
        let tokens = &mut file.buffers.positions;
        tokens.clear();
        let outcomes = self
            .nodes
            .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
            .filter_map(|Numbered { id, node }| {
                if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
                    return None;
                }
                Some(LiteralAnswer {
                    id,
                    outcome: self.parsed_as_annotation(&syntax, node, tokens, carrier),
                })
            });
        self.writer.parse_rows(&syntax, outcomes, words, memo, rows);
    }
}
