//! Parse preserved logical token spellings without decoding or concatenating bodies.
use super::constants::INCOMPLETE;

use super::types::RawSegments;
use super::types::{RawFormatBody, RawFormatToken};
use crate::domain::format_syntax::service::{argument_kind, flag_text, mapping_key, quantity_mode};
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows, SyntaxCompleteness};
use ryo_language::{Missing, ReportText};

/// Whether every token of a string was parsed.
/// Whether every token of a string was parsed.
pub(crate) fn segments_whole(parses: &[Option<FormatParseResult>]) -> SyntaxCompleteness {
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
/// Whether the file was read whole by its parser and lexer.
pub(crate) fn source_whole(
    file: &SyntaxFile<'_, impl ryo_language::Instruments>,
) -> SyntaxCompleteness {
    if file.completeness.syntax == SyntaxCompleteness::Incomplete {
        SyntaxCompleteness::Incomplete
    } else {
        file.completeness.lexical
    }
}

/// Check the ordinary string-token envelope and borrow its raw body unchanged.
pub(crate) fn body(token: RawFormatToken<'_>) -> Option<RawFormatBody<'_>> {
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

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct RawFormatService<I, N> {
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<I: ryo_language::Instruments, N: NodeServicePort> RawFormatService<I, N> {
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(nodes: N, instruments: I) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: ryo_language::Instruments, N: NodeServicePort + Send + Sync + 'static>
    super::interface::RawFormatServicePort for RawFormatService<I, N>
{
    type Nodes = N;

    fn field_rows(
        &self,
        mut segments: RawSegments<'_>,
        mut next: impl FnMut(&mut RawSegments<'_>) -> Option<ryo_language::Position>,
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
        let source = source_whole(syntax);
        let mut whole = source;
        while let Some(id) = next(&mut segments) {
            let RawSegments { tokens, parses } = &segments;
            if segments_whole(parses) == SyntaxCompleteness::Incomplete {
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
                        id: self.nodes.node_cell(syntax, id),
                        segment: self.nodes.node_cell(syntax, *token),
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
                            argument_kind(&field.argument),
                        ),
                        mapping_key: self.nodes.word(words, mapping_key(&field.argument)),
                        conversion: self
                            .nodes
                            .word(words, ryo_language::NameText::from(conversion)),
                        width_mode: ModelNamesService.fixed_word(
                            words,
                            memo,
                            quantity_mode(field.width),
                        ),
                        precision_mode: ModelNamesService.fixed_word(
                            words,
                            memo,
                            quantity_mode(field.precision),
                        ),
                        file: syntax.file,
                        span: self.nodes.span_at(syntax, *token),
                        flags: ModelNamesService.fixed_word(
                            words,
                            memo,
                            ryo_language::NameText::from(flag_text(field.flags).0),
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
