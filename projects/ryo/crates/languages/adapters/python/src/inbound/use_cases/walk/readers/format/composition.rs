//! Static binding from the Python composition to its percent-format grammar adapter.
use super::super::PercentRows;
use crate::domain::format_syntax::interface::WriteFormats;
use crate::domain::format_syntax::types::{FormatDialect, FormatInput, PercentOutcome};
use crate::domain::literal_facts::interface::LiteralValues;

use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;
use crate::domain::node_projection::interface::SemanticNodes;
use crate::domain::node_projection::types::{Numbered, SyntaxFile};
use crate::domain::relations::types::PythonFile;
use crate::domain::{nodes::types::Node, syntax::types::Kind};
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;

/// Fills decoded percent-format rows through an injected grammar and writer.
pub(crate) struct FormatReader<F, W, T, R> {
    /// Syntax projections for the provider.
    nodes: R,
    /// Selected string decoder.
    literals: std::sync::Arc<T>,
    /// Grammar selected at provider construction.
    port: std::sync::Arc<F>,
    /// Projection bound to the requested worker.
    writer: W,
}

impl<R: SemanticNodes, P, W: WriteFormats, T: LiteralValues> FormatReader<P, W, T, R>
where
    P: FormatSyntaxOutboundPort,
{
    /// Bind the injected grammar and worker at provider construction.
    pub(crate) fn new(
        nodes: R,
        literals: std::sync::Arc<T>,
        port: std::sync::Arc<P>,
        writer: W,
    ) -> Self {
        Self {
            nodes,
            literals,
            port,
            writer,
        }
    }

    /// Keep all grammar results, including malformed and unavailable answers.
    fn outcome(&self, id: ryo_language::Position, value: StringValue<'_>) -> PercentOutcome {
        let parsed = match value {
            StringValue::Known(text) => Some(self.port.parse(
                FormatInput(<&str>::from(text)),
                FormatDialect::PercentString,
            )),
            StringValue::Interpolated => None,
        };
        PercentOutcome { id, parsed }
    }

    /// Preserve the ordinary-then-interpolated traversal, releasing each parse before reading another.
    fn parsed_strings(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        joined: &mut TextBuffer,
    ) -> impl Iterator<Item = PercentOutcome> {
        [Node::Constant, Node::JoinedStr]
            .into_iter()
            .flat_map(move |kind| self.nodes.semantic_nodes_of_kind(file, Kind::Node(kind)))
            .filter_map(move |Numbered { id, node }| {
                let value = self.literals.string_value(node, joined)?;
                Some(self.outcome(id, value))
            })
    }
}

impl<R: SemanticNodes, P, W: WriteFormats, T: LiteralValues> PercentRows
    for FormatReader<P, W, T, R>
where
    P: FormatSyntaxOutboundPort,
{
    /// Writes `format-parse` rows for `file` into `rows`.
    fn fill_parse(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatParseRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.parsed_strings(&syntax, &mut file.buffers.text);
        self.writer.parse_rows(&syntax, outcomes, words, memo, rows);
    }

    /// Writes `format-field` rows for `file` into `rows`.
    fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatFieldRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.parsed_strings(&syntax, &mut file.buffers.text);
        self.writer.field_rows(&syntax, outcomes, words, memo, rows);
    }
}
