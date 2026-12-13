//! Parse preserved logical token spellings without decoding or concatenating bodies.
use super::constants::INCOMPLETE;
use super::interface::{RawFormat, SegmentStream, WriteRawFields};
use super::types::RawSegments;
use super::types::{RawFormatBody, RawFormatToken};
use crate::domain::format_syntax::interface::FormatSyntax as _;
use crate::domain::format_syntax::service::FormatSyntaxService;
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::{NodeRows as _, NodeWords as _};
use crate::domain::node::service::NodeService;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows, SyntaxCompleteness};
use ryo_language::{Missing, ReportText};

/// The `raw_format` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RawFormatService;

impl RawFormat for RawFormatService {
    type Writer<'i, I: ryo_language::Instruments + 'i, S: SegmentStream> =
        super::types::RawFieldWriter<'i, I, S>;
    fn writer<'i, I, S>(&self, instruments: &'i I, strings: S) -> Self::Writer<'i, I, S>
    where
        I: ryo_language::Instruments,
        S: SegmentStream,
    {
        super::types::RawFieldWriter {
            instruments,
            strings,
        }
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
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
    ) -> SyntaxCompleteness {
        if file.completeness.syntax == SyntaxCompleteness::Incomplete {
            SyntaxCompleteness::Incomplete
        } else {
            file.completeness.lexical
        }
    }

    fn body<'a>(&self, token: RawFormatToken<'a>) -> Option<RawFormatBody<'a>> {
        let token = token.0;
        let bytes = token.as_bytes();
        let prefix = usize::from(matches!(bytes.first(), Some(b'r' | b'R' | b'u' | b'U')));
        let quoted = token.get(prefix..)?;
        let quote = *quoted.as_bytes().first()?;
        if !matches!(quote, b'\'' | b'"') {
            return None;
        }
        let width = if quoted
            .as_bytes()
            .get(..3)
            .is_some_and(|first| first.iter().all(|byte| *byte == quote))
        {
            3
        } else {
            1
        };
        let end = quoted.len().checked_sub(width)?;
        if end < width
            || !quoted
                .as_bytes()
                .get(end..)?
                .iter()
                .all(|byte| *byte == quote)
        {
            return None;
        }
        quoted.get(width..end).map(RawFormatBody)
    }
}

impl<I, S> WriteRawFields for super::types::RawFieldWriter<'_, I, S>
where
    I: ryo_language::Instruments,
    S: SegmentStream,
{
    fn field_rows(
        &mut self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
        let source = RawFormatService.source_whole(syntax);
        let mut whole = source;
        while let Some(RawSegments { id, tokens, parses }) = self.strings.next_segments() {
            if RawFormatService.segments_whole(parses) == SyntaxCompleteness::Incomplete {
                whole = SyntaxCompleteness::Incomplete;
                continue;
            }
            if source == SyntaxCompleteness::Incomplete {
                continue;
            }
            let mut first_field = 0_usize;
            for (segment_index, (token, parse_result)) in
                tokens.iter().zip(parses.iter()).enumerate()
            {
                let Some(FormatParseResult::Parsed(segment_format)) = parse_result else {
                    continue;
                };
                for field in &segment_format.fields {
                    let mut buffer = [0_u8; 4];
                    let conversion = &*field.conversion.0.encode_utf8(&mut buffer);
                    let among = first_field.saturating_add(field.ordinal.0);
                    rows.write(RawFormatFieldRow {
                        id: NodeService.node_cell(syntax, id),
                        segment: NodeService.node_cell(syntax, *token),
                        segment_ordinal: ryo_language::Integer::from(
                            i64::try_from(segment_index).unwrap_or(i64::MAX),
                        ),
                        ordinal: ryo_language::Integer::from(
                            i64::try_from(among).unwrap_or(i64::MAX),
                        ),
                        segment_field_ordinal: ryo_language::Integer::from(
                            i64::try_from(field.ordinal.0).unwrap_or(i64::MAX),
                        ),
                        argument_kind: ModelNamesService.fixed_word(
                            words,
                            memo,
                            FormatSyntaxService.argument_kind(&field.argument),
                        ),
                        mapping_key: NodeService
                            .word(words, FormatSyntaxService.mapping_key(&field.argument)),
                        conversion: NodeService
                            .word(words, ryo_language::NameText::from(conversion)),
                        width_mode: ModelNamesService.fixed_word(
                            words,
                            memo,
                            FormatSyntaxService.quantity_mode(field.width),
                        ),
                        precision_mode: ModelNamesService.fixed_word(
                            words,
                            memo,
                            FormatSyntaxService.quantity_mode(field.precision),
                        ),
                        file: syntax.file,
                        span: NodeService.span_at(syntax, *token),
                        flags: ModelNamesService.fixed_word(
                            words,
                            memo,
                            ryo_language::NameText::from(
                                FormatSyntaxService.flag_text(field.flags).0,
                            ),
                        ),
                    });
                }
                first_field = first_field.saturating_add(segment_format.fields.len());
            }
        }
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
        self.instruments.leave(mark, &[]);
    }
}
