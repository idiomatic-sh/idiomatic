//! Inject the brace grammar into a language fact reader, independently of lint call policy.
use super::constants::PARTIAL_CAUSE;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::types::{BraceFieldContext, BraceFormatResult};
use crate::domain::spec_facts::constants::BRACE_STRING;
use crate::domain::standard_format_spec::interface::{
    StandardFormatSpecProjectionServicePort as _, StandardFormatSpecServicePort,
};
use crate::domain::standard_format_spec::types::{
    FStringInput, FormatSpecText, StandardFormatTarget,
};
use crate::inbound::use_cases::walk::readers::ProjectionReader;
use crate::inbound::use_cases::walk::readers::brace_format::composition;
use crate::inbound::use_cases::walk::readers::brace_format::types::BraceOutcome;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use ryo_language::Dictionary;
use ryo_language::FormatSpecificationRow;
use ryo_language::Integer;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::types::SyntaxCompleteness;

impl<
    Voc: NameBatchServicePort,
    B,
    I: StandardFormatSpecServicePort,
    G: NodeServicePort,
    Lit: LiteralFactsServicePort,
    Out,
> ProjectionReader<'_, (&B, &G, &Voc, &Lit, &I), Out>
where
    B: BraceFormatOutboundPort,
{
    /// Writes `format-specification` rows for `file` into `rows`.
    pub(crate) fn fill_spec(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<FormatSpecificationRow>,
    {
        let (_, nodes, spelling, _, writer) = self.ports;
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let target = StandardFormatTarget::from(file.target);
        let whole = SyntaxCompleteness::Complete;
        let outcomes = self.parsed_strings(syntax, &mut file.buffers.text, &[Node::Constant]);
        let rows = &mut *self.rows;
        for BraceOutcome { id, parsed, .. } in outcomes {
            let Some(BraceFormatResult::Parsed(parsed)) = parsed else {
                continue;
            };
            for field in &parsed.fields {
                let Some(spec) = &field.format_spec else {
                    continue;
                };
                let nested = parsed.fields.iter().any(|each| {
                    matches!(each.context, BraceFieldContext::FormatSpec { parent_ordinal } if parent_ordinal == field.ordinal)
                });
                let outcome = writer.recognize(FormatSpecText(&spec.0), nested.into(), target);
                rows.write(FormatSpecificationRow {
                    id: nodes.node_cell(&syntax, id),
                    ordinal: Integer::from(i64::try_from(field.ordinal.0).unwrap_or(i64::MAX)),
                    parent_ordinal: composition::parent_ordinal(&field.context),
                    origin: nodes.node_cell(&syntax, id),
                    source_kind: spelling.fixed_word(words, memo, NameText::from(BRACE_STRING)),
                    value: spelling.word(words, NameText::from(spec.0.as_ref())),
                    outcome: spelling.fixed_word(words, memo, writer.label(outcome)),
                    invalid_type: writer.invalid_type_word(words, outcome),
                    selector: spelling.word(words, NameText::from(field.selector_text.0.as_ref())),
                    conversion: writer.conversion_word(
                        words,
                        crate::domain::standard_format_spec::types::ConversionChoice::from(
                            field.conversion,
                        ),
                    ),
                    file: syntax.file,
                    span: nodes.span_at(&syntax, id),
                });
            }
        }
        I::Projection::from((writer, &mut *rows)).fstring_rows(
            FStringInput {
                syntax: &syntax,
                target,
                memo,
                owned: &mut file.buffers.owned,
                text: &mut file.buffers.text,
            },
            words,
        );
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(PARTIAL_CAUSE), Missing::Any);
        }
    }
}
