//! Static raw-token reader binding; ordinary decoded format demand remains independent.
use crate::domain::format_syntax::constants::{NO_CHARACTER, PERCENT_STRING};
use crate::domain::format_syntax::types::FormatParseSlot;
use crate::domain::format_syntax::types::{
    DynamicInput, ErrorParts, FormatDialect, FormatInput, Summarized,
};
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::types::RawFormatBodyMatch;
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::TokenPositions;
use crate::domain::node::types::{NodePosition, Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::constants::INCOMPLETE;
use crate::domain::raw_format::interface::{
    RawFormatProjectionServicePort as _, RawFormatServicePort,
};
use crate::domain::raw_format::types::{
    RawFormatToken, RawSegment, RawSegmentItem, SegmentOrdinal,
};
use crate::domain::syntax::types::Kind;
use crate::inbound::use_cases::walk::readers::ProjectionReader;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use ruff_python_ast::AnyNodeRef;
use ryo_language::Column;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Integer;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::RawFormatFieldRow;
use ryo_language::RawFormatSegment;
use ryo_language::RawFormatSegmentColumn;
use ryo_language::RawFormatSegmentRow;
use ryo_language::RelationsItem;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::SignedCellCount;
use ryo_language::TokenText;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::FillExtent;

/// Mutable state reused while filling segments of one string node.
#[derive(Debug)]
struct SegmentRead<'m> {
    /// Fixed names written so far.
    memo: &'m mut FixedWords,
    /// String tokens in source order.
    tokens: &'m mut TokenPositions,
    /// Percent-format parse result per token body.
    parses: &'m mut Vec<FormatParseSlot>,
}

/// Syntax tree and target string node inspected by `raw_segments`.
#[derive(Clone, Copy)]
struct RawNodeInput<'a> {
    /// Syntax file owning `node`.
    file: &'a SyntaxFile<'a>,
    /// String literal node whose raw tokens are parsed.
    node: AnyNodeRef<'a>,
}

/// Collects string tokens of `input.node` and parses each token body with the injected port.
fn raw_segments<F, W, G, T>(
    port: &F,
    writer: &W,
    nodes: &G,
    literals: &T,
    input: RawNodeInput<'_>,
    tokens: &mut TokenPositions,
    parses: &mut Vec<FormatParseSlot>,
) where
    F: FormatSyntaxOutboundPort,
    W: RawFormatServicePort<Nodes = G>,
    G: NodeServicePort,
    T: LiteralFactsServicePort,
{
    parses.clear();
    literals.string_tokens(input.file, input.node, tokens);
    parses.extend(tokens.0.iter().map(|token| {
        let spelling = match writer.decoded(input.file.table, *token) {
            TokenText::Decoded(text) => text,
            TokenText::AsWritten => nodes.written(input.file, *token),
        };
        match literals.raw_body(RawFormatToken(<&str>::from(spelling))) {
            RawFormatBodyMatch::Body(raw) => FormatParseSlot::Parsed(
                port.parse(FormatInput(raw.0), FormatDialect::PercentString),
            ),
            RawFormatBodyMatch::NotOrdinaryString => FormatParseSlot::Unparsed,
        }
    }));
}

impl<Voc: NameBatchServicePort, F, W, G: NodeServicePort, T: LiteralFactsServicePort, Out>
    ProjectionReader<'_, (&F, &W, &G, &T, &Voc), Out>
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
        if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
            return SyntaxCompleteness::Complete;
        }
        let (port, writer, nodes, literals, spelling) = self.ports;
        raw_segments(
            port,
            writer,
            nodes,
            literals,
            RawNodeInput { file: syntax, node },
            read.tokens,
            read.parses,
        );
        for (ordinal, (token, parsed)) in read.tokens.0.iter().zip(read.parses.iter()).enumerate() {
            let parsed_ref = match parsed {
                FormatParseSlot::Parsed(result) => Some(result),
                FormatParseSlot::Unparsed => None,
            };
            let summary = Summarized::from((parsed_ref, DynamicInput::NotObserved));
            let errors = ErrorParts::from(parsed_ref);
            let mut buffer = [0_u8; 4];
            let character = match errors.character {
                Some(character) => &*character.0.encode_utf8(&mut buffer),
                None => NO_CHARACTER,
            };
            self.rows.write(RawFormatSegmentRow {
                id: nodes.node_cell(syntax, id),
                segment: nodes.node_cell(syntax, *token),
                segment_ordinal: Integer::from(SignedCellCount::from_index(ordinal).0),
                dialect: spelling.fixed_word(words, read.memo, NameText::from(PERCENT_STRING)),
                outcome: spelling.fixed_word(words, read.memo, summary.outcome),
                error_category: spelling.fixed_word(words, read.memo, errors.category),
                error_character: spelling.word(words, NameText::from(character)),
                error_index: errors.index,
                positional_consumption: Integer::from(
                    SignedCellCount::from_index(summary.summary.positional_consumption.0).0,
                ),
                mapping_present: Flag::from(summary.summary.mapping_present),
                dynamic_width: Flag::from(summary.summary.dynamic_width),
                dynamic_precision: Flag::from(summary.summary.dynamic_precision),
                file: syntax.file,
                span: nodes.span_at(syntax, *token),
            });
        }
        writer.segments_whole(read.parses)
    }

    /// Fills `raw-format-segment`, supporting keyed fills by `RawFormatSegmentColumn::Id`.
    pub(crate) fn fill_raw_segment(
        &mut self,
        file: &mut PythonFile<'_>,
        words: &mut Dictionary,
        demand: &Demand,
    ) -> Fill
    where
        Out: Rows<RawFormatSegmentRow>,
    {
        let (_, writer, nodes, _, _) = self.ports;
        let syntax = file.syntax;
        let mut whole = writer.source_whole(syntax.completeness);
        if let Demand::Key { column, key } = demand {
            let key_pos = <RawFormatSegment as RelationsItem>::TYPED_COLUMNS
                .iter()
                .position(|col| {
                    Column::RawFormatSegment(*col)
                        == Column::RawFormatSegment(RawFormatSegmentColumn::Id)
                });
            let asked = usize::try_from(u32::from(*column)).unwrap_or(usize::MAX);
            if key_pos == Some(asked) {
                let found = match nodes.keyed_id(syntax.file, *key) {
                    NodePosition::Present(id) => match nodes.semantic_node(&syntax, id) {
                        FoundNode::Present(node) => Some(Numbered { id, node }),
                        FoundNode::Absent => None,
                    },
                    NodePosition::Absent => None,
                };
                if let Some(numbered) = found {
                    file.buffers.positions.0.clear();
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
        file.buffers.positions.0.clear();
        file.buffers.format_parses.clear();
        let mut read = SegmentRead {
            memo: &mut file.model.words.get_mut().fixed,
            tokens: &mut file.buffers.positions,
            parses: &mut file.buffers.format_parses,
        };
        for numbered in nodes.semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant)) {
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
    pub(crate) fn fill_raw_field(&mut self, file: &mut PythonFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<RawFormatFieldRow>,
    {
        let (port, writer, nodes, literals, _) = self.ports;
        let syntax = file.syntax;
        file.buffers.positions.0.clear();
        file.buffers.format_parses.clear();
        let mut constant_nodes = nodes.semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant));
        let tokens = &mut file.buffers.positions;
        let parses = &mut file.buffers.format_parses;
        let mut pending = None;
        // Only publish tokens after the entire literal has been checked. Move each
        // answer out of the existing scratch vector without copying its fields.
        let segments = std::iter::from_fn(move || {
            let (id, ordinal) = if let Some(current) = pending.take() {
                current
            } else {
                let Numbered { id, node } = constant_nodes
                    .find(|item| matches!(item.node, AnyNodeRef::ExprStringLiteral(_)))?;
                raw_segments(
                    port,
                    writer,
                    nodes,
                    literals,
                    RawNodeInput {
                        file: &syntax,
                        node,
                    },
                    tokens,
                    parses,
                );
                if writer.segments_whole(parses) == SyntaxCompleteness::Incomplete {
                    return Some(RawSegmentItem::Missing);
                }
                (id, 0_usize)
            };
            if ordinal + 1 < tokens.0.len() {
                pending = Some((id, ordinal + 1));
            }
            let token = *tokens.0.get(ordinal)?;
            let slot = std::mem::replace(parses.get_mut(ordinal)?, FormatParseSlot::Unparsed);
            Some(match slot {
                FormatParseSlot::Parsed(result) => RawSegmentItem::Segment(RawSegment {
                    id,
                    token,
                    ordinal: SegmentOrdinal(ordinal),
                    result,
                }),
                FormatParseSlot::Unparsed => RawSegmentItem::Missing,
            })
        });
        W::Projection::from((writer, &mut *self.rows)).field_rows(
            segments,
            &syntax,
            words,
            &mut file.model.words.get_mut().fixed,
        );
    }
}
