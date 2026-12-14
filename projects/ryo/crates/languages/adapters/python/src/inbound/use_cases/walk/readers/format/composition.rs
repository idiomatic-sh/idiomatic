//! Static binding from the Python composition to its percent-format grammar adapter.
use crate::domain::format_syntax::interface::FormatSyntax as _;
use crate::domain::format_syntax::interface::WriteFormats as _;
use crate::domain::format_syntax::service::FormatSyntaxService;
use crate::domain::format_syntax::types::{
    FormatDialect, FormatInput, PercentOutcome, PercentWriter,
};
use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::literal_facts::types::StringValue;
use crate::domain::model::types::TextBuffer;
use crate::domain::node::interface::NodeServicePort;

use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::relations::types::PythonFile;
use crate::domain::{nodes::types::Node, syntax::types::Kind};
use crate::outbound::format_syntax::interface::FormatSyntaxPort;

/// Fills decoded percent-format rows through an injected grammar and writer.
pub(crate) struct FormatReader<'p, F, I, G> {
    /// Selected syntax reader.
    pub(crate) nodes: &'p G,

    /// Grammar selected at provider construction.
    port: &'p F,
    /// Projection bound to the requested worker.
    writer: PercentWriter<'p, I>,
}

impl<'p, P, I: ryo_language::Instruments, G: NodeServicePort> FormatReader<'p, P, I, G>
where
    P: FormatSyntaxPort,
{
    /// Bind the injected grammar and worker for one requested relation.
    pub(crate) fn new(port: &'p P, instruments: &'p I, nodes: &'p G) -> Self {
        Self {
            nodes,
            port,
            writer: FormatSyntaxService.writer(instruments),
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
                let value = LiteralFactsService.string_value(node, joined)?;
                Some(self.outcome(id, value))
            })
    }

    /// Writes `format-parse` rows for `file` into `rows`.
    pub(crate) fn fill_parse(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
            impl NodeServicePort,
        >,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatParseRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.parsed_strings(&syntax, &mut file.buffers.text);
        self.writer.parse_rows(&syntax, outcomes, words, memo, rows);
    }

    /// Writes `format-field` rows for `file` into `rows`.
    pub(crate) fn fill_field(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
            impl NodeServicePort,
        >,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatFieldRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let outcomes = self.parsed_strings(&syntax, &mut file.buffers.text);
        self.writer.field_rows(&syntax, outcomes, words, memo, rows);
    }
}
