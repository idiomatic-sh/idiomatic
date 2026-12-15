//! Parse preserved logical token spellings without decoding or concatenating bodies.
use super::constants::INCOMPLETE;

use super::types::{RawSegment, SegmentOrdinal};
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::format_syntax::types::{ArgumentSelection, FlagSpelling};
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows, SyntaxCompleteness};
use ryo_language::{Missing, ReportText};

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct RawFormatService<I, N, Voc, Q> {
    /// Resolves syntax properties on the current file.
    lookup: Q,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<
    Q: ryo_language::TreeLookup,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    N: NodeServicePort,
> RawFormatService<I, N, Voc, Q>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(lookup: Q, spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            lookup,
            spelling,
            instruments,
            nodes,
        }
    }
}

impl<
    Q: ryo_language::TreeLookup,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    N: NodeServicePort,
> super::interface::RawFormatServicePort for RawFormatService<I, N, Voc, Q>
{
    type Nodes = N;
    fn decoded<'f>(
        &self,
        columns: &'f ryo_language::FileColumns,
        at: ryo_language::Position,
    ) -> ryo_language::TokenText<'f> {
        self.lookup.decoded_of(columns, at)
    }

    /// Whether every token of a string was parsed.
    fn segments_whole(&self, parses: &[Option<FormatParseResult>]) -> SyntaxCompleteness {
        let unavailable = |parsed: &Option<FormatParseResult>| {
            matches!(parsed, None | Some(FormatParseResult::Unavailable))
        };
        if parses.is_empty() || parses.iter().any(unavailable) {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        }
    }

    /// Whether the file was read whole by its parser and lexer.
    fn source_whole(
        &self,
        completeness: crate::domain::node::types::Wholeness,
    ) -> SyntaxCompleteness {
        if completeness.syntax == SyntaxCompleteness::Incomplete {
            SyntaxCompleteness::Incomplete
        } else {
            completeness.lexical
        }
    }

    fn field_rows(
        &self,
        segments: impl Iterator<Item = Option<RawSegment>>,
        syntax: &SyntaxFile<'_>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<RawFormatFieldRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RawFieldWriter.field_rows)
            )));
        let source = self.source_whole(syntax.completeness);
        let mut whole = source;
        let mut first_field = 0_usize;
        for segment in segments {
            let Some(RawSegment {
                id,
                token,
                ordinal: SegmentOrdinal(segment_index),
                result,
            }) = segment
            else {
                whole = SyntaxCompleteness::Incomplete;
                continue;
            };
            if segment_index == 0 {
                first_field = 0;
            }
            if source == SyntaxCompleteness::Incomplete {
                continue;
            }
            let FormatParseResult::Parsed(segment_format) = result else {
                continue;
            };
            for field in &segment_format.fields {
                let mut buffer = [0_u8; 4];
                let selection = ArgumentSelection::from(&field.argument);
                let conversion = &*field.conversion.0.encode_utf8(&mut buffer);
                let among = first_field.saturating_add(field.ordinal.0);
                rows.write(RawFormatFieldRow {
                    id: self.nodes.node_cell(syntax, id),
                    segment: self.nodes.node_cell(syntax, token),
                    segment_ordinal: ryo_language::Integer::from(
                        i64::try_from(segment_index).unwrap_or(i64::MAX),
                    ),
                    ordinal: ryo_language::Integer::from(i64::try_from(among).unwrap_or(i64::MAX)),
                    segment_field_ordinal: ryo_language::Integer::from(
                        i64::try_from(field.ordinal.0).unwrap_or(i64::MAX),
                    ),
                    argument_kind: self.spelling.fixed_word(words, memo, selection.kind),
                    mapping_key: self.spelling.word(words, selection.key),
                    conversion: self
                        .spelling
                        .word(words, ryo_language::NameText::from(conversion)),
                    width_mode: self.spelling.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(field.width),
                    ),
                    precision_mode: self.spelling.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(field.precision),
                    ),
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, token),
                    flags: self.spelling.fixed_word(
                        words,
                        memo,
                        ryo_language::NameText::from(FlagSpelling::from(field.flags).0),
                    ),
                });
            }
            first_field = first_field.saturating_add(segment_format.fields.len());
        }
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
        self.instruments.leave(mark, &[]);
    }
}
