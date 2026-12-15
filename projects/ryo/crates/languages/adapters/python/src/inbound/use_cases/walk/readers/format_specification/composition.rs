//! Inject the brace grammar into a language fact reader, independently of lint call policy.
use super::constants::PARTIAL_CAUSE;
use crate::domain::node::interface::NodeServicePort;

use crate::domain::standard_format_spec::interface::StandardFormatSpec as _;
use crate::domain::standard_format_spec::interface::WriteFString;
use crate::domain::standard_format_spec::service::StandardFormatSpecService;
use crate::domain::standard_format_spec::types::FStringInput;

use crate::domain::raw_format::types::BraceFieldContext;
use crate::domain::relations::types::PythonFile;
use crate::domain::spec_facts::constants::BRACE_STRING;

use crate::domain::standard_format_spec::types::{FormatSpecText, StandardFormatTarget};
use crate::domain::syntax::service::kind_of;
use crate::domain::{
    nodes::types::Node, raw_format::types::BraceFormatResult, syntax::types::Kind,
};
use crate::inbound::use_cases::walk::readers::brace_format::composition::{
    BraceFormatReader, parent_ordinal,
};
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;

use ryo_language::TreeRead as _;

/// Reads the standard format specifications of whole string carriers through an injected brace port.
pub(crate) struct FormatSpecificationReader<'p, B, I, G, Voc> {
    /// Selected syntax reader.
    pub(crate) nodes: &'p G,
    /// Worker name encoder.
    pub(crate) spelling: &'p Voc,

    /// File-level interpolation analysis linked to this worker.
    pub(crate) writer: &'p I,
    /// Injected brace-format parser port.
    pub(crate) port: &'p B,
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    B,
    I: WriteFString,
    G: NodeServicePort,
> FormatSpecificationReader<'_, B, I, G, Voc>
where
    B: BraceFormatOutboundPort,
{
    /// Writes `format-specification` rows for `file` into `rows`.
    pub(crate) fn fill_spec(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
            impl NodeServicePort,
        >,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatSpecificationRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let target = StandardFormatTarget::from(file.target);
        let whole = ryo_language::SyntaxCompleteness::Complete;
        let brace = BraceFormatReader {
            spelling: self.spelling,
            port: self.port,
            nodes: self.nodes,
        };
        brace.parsed_strings(&syntax, &mut file.buffers.text, &mut |id, parsed, _unknown| {
            if kind_of((syntax.table).kind_of(id)) != Kind::Node(Node::Constant) {
                return;
            }
            let Some(BraceFormatResult::Parsed(parsed)) = parsed else {
                return;
            };
            for field in &parsed.fields {
                let Some(spec) = &field.format_spec else {
                    continue;
                };
                let nested = parsed.fields.iter().any(|each| {
                    matches!(each.context, BraceFieldContext::FormatSpec { parent_ordinal } if parent_ordinal == field.ordinal)
                });
                let outcome = StandardFormatSpecService.recognize(FormatSpecText(&spec.0), nested.into(), target);
                rows.write(ryo_language::FormatSpecificationRow {
                    id: self.nodes.node_cell(&syntax, id),
                    ordinal: ryo_language::Integer::from(i64::try_from(field.ordinal.0).unwrap_or(i64::MAX)),
                    parent_ordinal: parent_ordinal(&field.context),
                    origin: self.nodes.node_cell(&syntax, id),
                    source_kind: self.spelling.fixed_word(words, memo, ryo_language::NameText::from(BRACE_STRING)),
                    value: self.spelling.word(words, ryo_language::NameText::from(spec.0.as_ref())),
                    outcome: self.spelling.fixed_word(words, memo, StandardFormatSpecService.label(outcome)),
                    invalid_type: self.writer.invalid_type_word(words, outcome),
                    selector: self.spelling.word(words, ryo_language::NameText::from(field.selector_text.0.as_ref())),
                    conversion: self.writer.conversion_word(words, field.conversion),
                    file: syntax.file,
                    span: self.nodes.span_at(&syntax, id),
                });
            }
        });
        self.writer.fstring_rows(
            FStringInput {
                syntax: &syntax,
                target,
                memo,
                owned: &mut file.buffers.owned,
                text: &mut file.buffers.text,
            },
            words,
            rows,
        );
        if whole == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(PARTIAL_CAUSE),
                ryo_language::Missing::Any,
            );
        }
    }
}
