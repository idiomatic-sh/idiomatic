//! Inject the brace grammar into a language fact reader, independently of lint call policy.
use super::constants::PARTIAL_CAUSE;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::standard_format_spec::interface::StandardFormatSpec as _;
use crate::domain::standard_format_spec::interface::WriteFString as _;
use crate::domain::standard_format_spec::service::StandardFormatSpecService;
use crate::domain::standard_format_spec::types::{FStringInput, FStringWriter};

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
use crate::outbound::brace_format::interface::BraceFormatPort;

use ryo_language::TreeRead as _;

/// Reads the standard format specifications of whole string carriers through an injected brace port.
pub(crate) struct FormatSpecificationReader<'p, B, I> {
    /// File-level interpolation analysis linked to this worker.
    pub(crate) writer: FStringWriter<'p, I>,
    /// Injected brace-format parser port.
    pub(crate) port: &'p B,
}

impl<B, I: ryo_language::Instruments> FormatSpecificationReader<'_, B, I>
where
    B: BraceFormatPort,
{
    /// Writes `format-specification` rows for `file` into `rows`.
    pub(crate) fn fill_spec(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
            impl crate::domain::node::interface::NodeServicePort,
        >,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatSpecificationRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let target = StandardFormatTarget::from(file.target);
        let whole = ryo_language::SyntaxCompleteness::Complete;
        let brace = BraceFormatReader { port: self.port };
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
                    id: NodeService.node_cell(&syntax, id),
                    ordinal: ryo_language::Integer::from(i64::try_from(field.ordinal.0).unwrap_or(i64::MAX)),
                    parent_ordinal: parent_ordinal(&field.context),
                    origin: NodeService.node_cell(&syntax, id),
                    source_kind: ModelNamesService.fixed_word(words, memo, ryo_language::NameText::from(BRACE_STRING)),
                    value: NodeService.word(words, ryo_language::NameText::from(spec.0.as_ref())),
                    outcome: ModelNamesService.fixed_word(words, memo, StandardFormatSpecService.label(outcome)),
                    invalid_type: StandardFormatSpecService.invalid_type_word(words, outcome),
                    selector: NodeService.word(words, ryo_language::NameText::from(field.selector_text.0.as_ref())),
                    conversion: StandardFormatSpecService.conversion_word(words, field.conversion),
                    file: syntax.file,
                    span: NodeService.span_at(&syntax, id),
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
