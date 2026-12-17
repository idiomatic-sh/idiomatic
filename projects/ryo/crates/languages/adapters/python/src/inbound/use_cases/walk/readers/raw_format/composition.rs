//! Static raw-token reader binding; ordinary decoded format demand remains independent.
use crate::domain::format_syntax::constants::{NO_CHARACTER, PERCENT_STRING};
use crate::domain::format_syntax::types::{
    DynamicInput, ErrorParts, FormatDialect, FormatInput, FormatParseResult, Summarized,
};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::inbound::use_cases::walk::readers::ProjectionReader;

use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::constants::INCOMPLETE;
use crate::domain::raw_format::interface::{
    RawFormatProjectionServicePort as _, RawFormatServicePort,
};
use crate::domain::raw_format::types::{RawFormatToken, RawSegment, SegmentOrdinal};
use crate::domain::syntax::types::Kind;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use ruff_python_ast::AnyNodeRef;
use ryo_language::Column;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Integer;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::RawFormatFieldRow;
use ryo_language::RawFormatSegment;
use ryo_language::RawFormatSegmentColumn;
use ryo_language::RawFormatSegmentRow;
use ryo_language::RelationsItem;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TokenText;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::FillExtent;

/// Fills `raw-format-segment` and `raw-format-field` rows through an injected `FormatSyntaxOutboundPort`.
pub(crate) struct RawFormatReader<'p, F, W, G, T, Voc> {
    /// Completeness and row projection for raw tokens.
    pub(crate) writer: &'p W,
    /// Selected syntax reader.
    pub(crate) nodes: &'p G,
    /// Worker name encoder.
    pub(crate) spelling: &'p Voc,
    /// Source string projection.
    pub(crate) literals: &'p T,

    /// Injected percent-format parser port.
    pub(crate) port: &'p F,
}

/// Mutable state reused while filling segments of one string node.
#[derive(Debug)]
struct SegmentRead<'m> {
    /// Fixed names written so far.
    memo: &'m mut FixedWords,
    /// String tokens in source order.
    tokens: &'m mut Vec<Position>,
    /// Percent-format parse result per token body.
    parses: &'m mut Vec<Option<FormatParseResult>>,
}

impl<Voc: NameBatchServicePort, F, W, G: NodeServicePort, T: LiteralFactsServicePort>
    RawFormatReader<'_, F, W, G, T, Voc>
where
    W: RawFormatServicePort<Nodes = G>,
    F: FormatSyntaxOutboundPort,
{
    /// Collects string tokens of `node` and parses each token body with the injected port.
    fn raw_segments(
        &self,
        file: &SyntaxFile<'_>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<Position>,
        parses: &mut Vec<Option<FormatParseResult>>,
    ) {
        parses.clear();
        self.literals.string_tokens(file, node, tokens);
        parses.extend(tokens.iter().map(|token| {
            let spelling = match self.writer.decoded(file.table, *token) {
                TokenText::Decoded(text) => text,
                TokenText::AsWritten => self.nodes.written(file, *token),
            };
            self.literals
                .raw_body(RawFormatToken(<&str>::from(spelling)))
                .map(|raw| {
                    self.port
                        .parse(FormatInput(raw.0), FormatDialect::PercentString)
                })
        }));
    }
}
impl<Voc: NameBatchServicePort, F, W, G: NodeServicePort, T: LiteralFactsServicePort, Out>
    ProjectionReader<'_, RawFormatReader<'_, F, W, G, T, Voc>, Out>
where
    W: RawFormatServicePort<Nodes = G>,
    F: FormatSyntaxOutboundPort,
{
    /// Writes `raw-format-segment` rows for one string node.
    fn segment_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        words: &mut Dictionary,
        read: &mut SegmentRead<'_>,
        Numbered { id, node }: Numbered<'_>,
    ) -> SyntaxCompleteness
    where
        Out: Rows<RawFormatSegmentRow>,
    {
        let rows = &mut *self.rows;
        if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
            return SyntaxCompleteness::Complete;
        }
        self.reader
            .raw_segments(syntax, node, read.tokens, read.parses);
        for (ordinal, (token, parsed)) in read.tokens.iter().zip(read.parses.iter()).enumerate() {
            let summary = Summarized::from((parsed.as_ref(), DynamicInput::NotObserved));
            let errors = ErrorParts::from(parsed.as_ref());
            let mut buffer = [0_u8; 4];
            let character = match errors.character {
                Some(character) => &*character.0.encode_utf8(&mut buffer),
                None => NO_CHARACTER,
            };
            rows.write(RawFormatSegmentRow {
                id: self.reader.nodes.node_cell(syntax, id),
                segment: self.reader.nodes.node_cell(syntax, *token),
                segment_ordinal: Integer::from(i64::try_from(ordinal).unwrap_or(i64::MAX)),
                dialect: self.reader.spelling.fixed_word(
                    words,
                    read.memo,
                    NameText::from(PERCENT_STRING),
                ),
                outcome: self
                    .reader
                    .spelling
                    .fixed_word(words, read.memo, summary.outcome),
                error_category: self
                    .reader
                    .spelling
                    .fixed_word(words, read.memo, errors.category),
                error_character: self.reader.spelling.word(words, NameText::from(character)),
                error_index: errors.index,
                positional_consumption: Integer::from(
                    i64::try_from(summary.summary.positional_consumption.0).unwrap_or(i64::MAX),
                ),
                mapping_present: Flag::from(summary.summary.mapping_present),
                dynamic_width: Flag::from(summary.summary.dynamic_width),
                dynamic_precision: Flag::from(summary.summary.dynamic_precision),
                file: syntax.file,
                span: self.reader.nodes.span_at(syntax, *token),
            });
        }
        self.reader.writer.segments_whole(read.parses)
    }

    /// Fills `raw-format-segment`, supporting keyed fills by `RawFormatSegmentColumn::Id`.
    pub(crate) fn fill_segment(
        &mut self,
        file: &mut PythonFile<'_>,
        words: &mut Dictionary,
        demand: &Demand,
    ) -> Fill
    where
        Out: Rows<RawFormatSegmentRow>,
    {
        let syntax = file.syntax;
        let mut whole = self.reader.writer.source_whole(syntax.completeness);
        if let Demand::Key { column, key } = demand {
            let key_pos = <RawFormatSegment as RelationsItem>::TYPED_COLUMNS
                .iter()
                .position(|col| {
                    Column::RawFormatSegment(*col)
                        == Column::RawFormatSegment(RawFormatSegmentColumn::Id)
                });
            let asked = usize::try_from(u32::from(*column)).unwrap_or(usize::MAX);
            if key_pos == Some(asked) {
                let found = self
                    .reader
                    .nodes
                    .keyed_id(syntax.file, *key)
                    .and_then(|id| {
                        self.reader
                            .nodes
                            .semantic_node(&syntax, id)
                            .map(|node| Numbered { id, node })
                    });
                if let Some(numbered) = found {
                    file.buffers.positions.clear();
                    file.buffers.format_parses.clear();
                    let mut read = SegmentRead {
                        memo: &mut file.model.words.get_mut().fixed,
                        tokens: &mut file.buffers.positions,
                        parses: &mut file.buffers.format_parses,
                    };
                    if self.segment_rows(&syntax, words, &mut read, numbered)
                        == SyntaxCompleteness::Incomplete
                    {
                        whole = SyntaxCompleteness::Incomplete;
                    }
                }
                if whole == SyntaxCompleteness::Incomplete {
                    self.rows
                        .partial(ReportText::from(INCOMPLETE), Missing::Any);
                }
                return Fill::Written(FillExtent::Asked);
            }
        }
        file.buffers.positions.clear();
        file.buffers.format_parses.clear();
        let mut read = SegmentRead {
            memo: &mut file.model.words.get_mut().fixed,
            tokens: &mut file.buffers.positions,
            parses: &mut file.buffers.format_parses,
        };
        for numbered in self
            .reader
            .nodes
            .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
        {
            if self.segment_rows(&syntax, words, &mut read, numbered)
                == SyntaxCompleteness::Incomplete
            {
                whole = SyntaxCompleteness::Incomplete;
            }
        }
        if whole == SyntaxCompleteness::Incomplete {
            self.rows
                .partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
        Fill::Written(FillExtent::Whole)
    }
    /// Reuse the file's scratch buffers without staging the parsed file.
    pub(crate) fn fill_field(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<RawFormatFieldRow>,
    {
        let rows = &mut *self.rows;
        let syntax = file.syntax;
        file.buffers.positions.clear();
        file.buffers.format_parses.clear();
        let mut nodes = self
            .reader
            .nodes
            .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant));
        let tokens = &mut file.buffers.positions;
        let parses = &mut file.buffers.format_parses;
        let mut pending = None;
        // Only publish tokens after the entire literal has been checked. Move each
        // answer out of the existing scratch vector without copying its fields.
        let segments = std::iter::from_fn(|| {
            let (id, ordinal) = if let Some(current) = pending.take() {
                current
            } else {
                let Numbered { id, node } =
                    nodes.find(|item| matches!(item.node, AnyNodeRef::ExprStringLiteral(_)))?;
                self.reader.raw_segments(&syntax, node, tokens, parses);
                if self.reader.writer.segments_whole(parses) == SyntaxCompleteness::Incomplete {
                    return Some(None);
                }
                (id, 0_usize)
            };
            if ordinal + 1 < tokens.len() {
                pending = Some((id, ordinal + 1));
            }
            let token = *tokens.get(ordinal)?;
            Some(parses.get_mut(ordinal)?.take().map(|result| RawSegment {
                id,
                token,
                ordinal: SegmentOrdinal(ordinal),
                result,
            }))
        });
        W::Projection::from((self.reader.writer, &mut *rows)).field_rows(
            segments,
            &syntax,
            words,
            &mut file.model.words.get_mut().fixed,
        );
    }
}
