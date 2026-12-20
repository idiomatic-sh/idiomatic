//! Parse preserved logical token spellings without decoding or concatenating bodies.
use super::constants::INCOMPLETE;
use super::interface::{RawFormatProjectionServicePort, RawFormatServicePort};
use super::types::{RawSegment, RawSegmentItem, SegmentOrdinal};
use crate::domain::format_syntax::types::FormatParseSlot;
use crate::domain::format_syntax::types::{ArgumentSelection, FlagSpelling, FormatParseResult};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::TokenInputs;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RawFormatFieldRow;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TokenText;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::types::SyntaxCompleteness;

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct RawFormatService<I, Source, Out = ()> {
    /// Provider recorder.
    instruments: I,
    /// Dependencies of the worker or a reference to that worker for one request.
    segments: Source,
    /// Row destination for one request.
    rows: Out,
}

impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    RawFormatService<I, TokenInputs<N, Voc, Q>>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(lookup: Q, spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            instruments,
            segments: TokenInputs {
                lookup,
                spelling,
                nodes,
            },
            rows: (),
        }
    }
}

impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    RawFormatServicePort for RawFormatService<I, TokenInputs<N, Voc, Q>>
{
    type Nodes = N;
    fn decoded<'f>(&self, columns: &'f FileColumns, at: Position) -> TokenText<'f> {
        self.segments.lookup.decoded_of(columns, at)
    }

    /// Whether every token of a string was parsed.
    fn segments_whole(&self, parses: &[FormatParseSlot]) -> SyntaxCompleteness {
        let unavailable = |parsed: &FormatParseSlot| {
            matches!(
                parsed,
                FormatParseSlot::Unparsed | FormatParseSlot::Parsed(FormatParseResult::Unavailable)
            )
        };
        if parses.is_empty() || parses.iter().any(unavailable) {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        }
    }

    /// Whether the file was read whole by its parser and lexer.
    fn source_whole(&self, completeness: Wholeness) -> SyntaxCompleteness {
        if completeness.syntax == SyntaxCompleteness::Incomplete {
            SyntaxCompleteness::Incomplete
        } else {
            completeness.lexical
        }
    }

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = RawFormatService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
}
impl<'a, Out, I: Instruments, Worker: RawFormatServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)> for RawFormatService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((segments, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            segments,
            rows,
            instruments: segments.instruments(),
        }
    }
}
impl<Q: TreeLookup, Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort, Out>
    RawFormatProjectionServicePort<Out>
    for RawFormatService<&I, &RawFormatService<I, TokenInputs<N, Voc, Q>>, &mut Out>
{
    fn field_rows(
        &mut self,
        segments: impl Iterator<Item = RawSegmentItem>,
        syntax: &SyntaxFile<'_>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<RawFormatFieldRow>,
    {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RawFieldWriter.field_rows)
        )));
        let source = self.segments.source_whole(syntax.completeness);
        let mut whole = source;
        let mut first_field = 0_usize;
        for segment in segments {
            let RawSegmentItem::Segment(RawSegment {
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
                self.rows.write(RawFormatFieldRow {
                    id: self.segments.segments.nodes.node_cell(syntax, id),
                    segment: self.segments.segments.nodes.node_cell(syntax, token),
                    segment_ordinal: Integer::from(
                        ryo_language::Count::from(segment_index).integer(),
                    ),
                    ordinal: Integer::from(ryo_language::Count::from(among).integer()),
                    segment_field_ordinal: Integer::from(
                        ryo_language::Count::from(field.ordinal.0).integer(),
                    ),
                    argument_kind: self.segments.segments.spelling.fixed_word(
                        words,
                        memo,
                        selection.kind,
                    ),
                    mapping_key: self.segments.segments.spelling.word(words, selection.key),
                    conversion: self
                        .segments
                        .segments
                        .spelling
                        .word(words, NameText::from(conversion)),
                    width_mode: self.segments.segments.spelling.fixed_word(
                        words,
                        memo,
                        NameText::from(field.width),
                    ),
                    precision_mode: self.segments.segments.spelling.fixed_word(
                        words,
                        memo,
                        NameText::from(field.precision),
                    ),
                    file: syntax.file,
                    span: self.segments.segments.nodes.span_at(syntax, token),
                    flags: self.segments.segments.spelling.fixed_word(
                        words,
                        memo,
                        NameText::from(FlagSpelling::from(field.flags).0),
                    ),
                });
            }
            first_field = first_field.saturating_add(segment_format.fields.len());
        }
        if whole == SyntaxCompleteness::Incomplete {
            self.rows
                .partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
        self.instruments.leave(mark, &[]);
    }
}
