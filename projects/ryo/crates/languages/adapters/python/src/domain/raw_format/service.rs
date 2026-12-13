//! Parse preserved logical token spellings without decoding or concatenating bodies.
use super::constants::INCOMPLETE;
use super::interface::{RawFormat, SegmentStream, WriteRawFields};
use super::types::RawSegments;
use super::types::{RawFormatBody, RawFormatToken};
use crate::domain::format_syntax::interface::FormatSyntax;
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::{NodeRows, NodeWords};
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows, SyntaxCompleteness};
use ryo_language::{Missing, ReportText};

/// The `raw_format` concept's implementation.
#[derive(Debug)]
pub(crate) struct RawFormatService<I, N, W, F> {
    /// File-local node identities and spans.
    nodes: N,
    /// Interned vocabulary for this worker.
    names: W,
    /// Percent-format projection shared by segment and field readers.
    format: F,
    /// Measuring kit selected at provider construction.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, W, F> RawFormatService<I, N, W, F> {
    /// Bind all projections to the worker.
    pub(crate) const fn new(nodes: N, names: W, format: F, instruments: I) -> Self {
        Self {
            nodes,
            names,
            format,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, N: NodeRows + NodeWords, W: ModelNames, F: FormatSyntax>
    RawFormat for RawFormatService<I, N, W, F>
{
    type Writer<'i, S: SegmentStream>
        = super::types::RawFieldWriter<'i, S, Self>
    where
        Self: 'i;

    fn format(&self) -> &impl FormatSyntax {
        &self.format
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

impl<
    'i,
    I: ryo_language::Instruments,
    N: NodeRows + NodeWords,
    W: ModelNames,
    F: FormatSyntax,
    S: SegmentStream,
> WriteRawFields<'i, S, RawFormatService<I, N, W, F>>
    for super::types::RawFieldWriter<'i, S, RawFormatService<I, N, W, F>>
{
    fn new(policy: &'i RawFormatService<I, N, W, F>, strings: S) -> Self {
        Self { policy, strings }
    }

    fn field_rows(
        &mut self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl Rows<RawFormatFieldRow>,
    ) {
        let mark = self
            .policy
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RawFieldWriter.field_rows)
            )));
        let source = self.policy.source_whole(syntax);
        let mut whole = source;
        while let Some(RawSegments { id, tokens, parses }) = self.strings.next_segments() {
            if self.policy.segments_whole(parses) == SyntaxCompleteness::Incomplete {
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
                        id: self.policy.nodes.node_cell(syntax, id),
                        segment: self.policy.nodes.node_cell(syntax, *token),
                        segment_ordinal: ryo_language::Integer::from(
                            i64::try_from(segment_index).unwrap_or(i64::MAX),
                        ),
                        ordinal: ryo_language::Integer::from(
                            i64::try_from(among).unwrap_or(i64::MAX),
                        ),
                        segment_field_ordinal: ryo_language::Integer::from(
                            i64::try_from(field.ordinal.0).unwrap_or(i64::MAX),
                        ),
                        argument_kind: self.policy.names.fixed_word(
                            words,
                            memo,
                            self.policy.format.argument_kind(&field.argument),
                        ),
                        mapping_key: self
                            .policy
                            .nodes
                            .word(words, self.policy.format.mapping_key(&field.argument)),
                        conversion: self
                            .policy
                            .nodes
                            .word(words, ryo_language::NameText::from(conversion)),
                        width_mode: self.policy.names.fixed_word(
                            words,
                            memo,
                            self.policy.format.quantity_mode(field.width),
                        ),
                        precision_mode: self.policy.names.fixed_word(
                            words,
                            memo,
                            self.policy.format.quantity_mode(field.precision),
                        ),
                        file: syntax.file,
                        span: self.policy.nodes.span_at(syntax, *token),
                        flags: self.policy.names.fixed_word(
                            words,
                            memo,
                            ryo_language::NameText::from(
                                self.policy.format.flag_text(field.flags).0,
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
        self.policy.instruments.leave(mark, &[]);
    }
}
