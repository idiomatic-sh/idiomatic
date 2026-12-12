//! Static raw-token reader binding; ordinary decoded format demand remains independent.

use crate::domain::format_syntax::interface::FormatSyntax as _;
use crate::domain::format_syntax::service::FormatSyntaxService;
use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::raw_format::interface::RawFormat as _;
use crate::domain::raw_format::service::RawFormatService;
use crate::domain::relations::types::PythonFile;

use crate::domain::format_syntax::types::{
    DynamicInput, FormatDialect, FormatInput, FormatParseResult,
};

use crate::domain::model_names::types::FixedWords;

use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::constants::INCOMPLETE;

use crate::domain::format_syntax::constants::{NO_CHARACTER, PERCENT_STRING};
use crate::domain::raw_format::types::RawFormatToken;
use crate::domain::syntax::types::Kind;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use ruff_python_ast::AnyNodeRef;
use ryo_language::{
    Column, Demand, Dictionary, Fill, FillExtent, Missing, RawFormatFieldRow,
    RawFormatSegmentColumn, RawFormatSegmentRow, ReportText, Rows, SyntaxCompleteness,
};

/// Fills `raw-format-segment` and `raw-format-field` rows through an injected `FormatSyntaxPort`.
pub(crate) struct RawFormatReader<'p, F> {
    /// Injected percent-format parser port.
    pub(crate) port: &'p F,
}

/// Whether every token of a string was parsed.
fn segments_whole(parses: &[Option<FormatParseResult>]) -> SyntaxCompleteness {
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
fn source_whole(file: &SyntaxFile<'_>) -> SyntaxCompleteness {
    if file.completeness.syntax == SyntaxCompleteness::Incomplete {
        SyntaxCompleteness::Incomplete
    } else {
        file.completeness.lexical
    }
}

/// Mutable state reused while filling segments of one string node.
#[derive(Debug)]
struct SegmentRead<'m> {
    /// Fixed names written so far.
    memo: &'m mut FixedWords,
    /// String tokens in source order.
    tokens: &'m mut Vec<ryo_language::Position>,
    /// Percent-format parse result per token body.
    parses: &'m mut Vec<Option<FormatParseResult>>,
}

impl<F> RawFormatReader<'_, F>
where
    F: FormatSyntaxPort,
{
    /// Collects string tokens of `node` and parses each token body with the injected port.
    fn raw_segments(
        &self,
        file: &SyntaxFile<'_>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<ryo_language::Position>,
        parses: &mut Vec<Option<FormatParseResult>>,
    ) {
        parses.clear();
        LiteralFactsService.string_tokens(file, node, tokens);
        parses.extend(tokens.iter().map(|token| {
            let spelling = match ryo_language::TreeText::decoded_of(file.table, *token) {
                ryo_language::TokenText::Decoded(text) => text,
                ryo_language::TokenText::AsWritten => NodeService.written(file, *token),
            };
            RawFormatService
                .body(RawFormatToken(<&str>::from(spelling)))
                .map(|raw| {
                    self.port
                        .parse(FormatInput(raw.0), FormatDialect::PercentString)
                })
        }));
    }

    /// Writes `raw-format-segment` rows for one string node.
    fn segment_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        words: &mut Dictionary,
        read: &mut SegmentRead<'_>,
        Numbered { id, node }: Numbered<'_>,
        rows: &mut impl Rows<RawFormatSegmentRow>,
    ) -> SyntaxCompleteness {
        if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
            return SyntaxCompleteness::Complete;
        }
        self.raw_segments(syntax, node, read.tokens, read.parses);
        for (ordinal, (token, parsed)) in read.tokens.iter().zip(read.parses.iter()).enumerate() {
            let summary =
                FormatSyntaxService.summary_of(parsed.as_ref(), DynamicInput::NotObserved);
            let errors = FormatSyntaxService.error_parts(parsed.as_ref());
            let mut buffer = [0_u8; 4];
            let character = match errors.character {
                Some(character) => &*character.0.encode_utf8(&mut buffer),
                None => NO_CHARACTER,
            };
            rows.write(RawFormatSegmentRow {
                id: NodeService.node_cell(syntax, id),
                segment: NodeService.node_cell(syntax, *token),
                segment_ordinal: ryo_language::Integer::from(
                    i64::try_from(ordinal).unwrap_or(i64::MAX),
                ),
                dialect: ModelNamesService.fixed_word(
                    words,
                    read.memo,
                    ryo_language::NameText::from(PERCENT_STRING),
                ),
                outcome: ModelNamesService.fixed_word(words, read.memo, summary.outcome),
                error_category: ModelNamesService.fixed_word(words, read.memo, errors.category),
                error_character: NodeService.word(words, ryo_language::NameText::from(character)),
                error_index: errors.index,
                positional_consumption: ryo_language::Integer::from(
                    i64::try_from(summary.summary.positional_consumption.0).unwrap_or(i64::MAX),
                ),
                mapping_present: FormatSyntaxService.property_flag(summary.summary.mapping_present),
                dynamic_width: FormatSyntaxService.property_flag(summary.summary.dynamic_width),
                dynamic_precision: FormatSyntaxService
                    .property_flag(summary.summary.dynamic_precision),
                file: syntax.file,
                span: NodeService.span_at(syntax, *token),
            });
        }
        segments_whole(read.parses)
    }

    /// Fills `raw-format-segment`, supporting keyed fills by `RawFormatSegmentColumn::Id`.
    pub(crate) fn fill_segment(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<RawFormatSegmentRow>,
    ) -> Fill {
        let syntax = file.syntax;
        let mut whole = source_whole(&syntax);
        if let Demand::Key { column, key } = demand {
            let key_pos =
                <ryo_language::RawFormatSegment as ryo_language::RelationsItem>::columns()
                    .iter()
                    .position(|col| {
                        Column::RawFormatSegment(*col)
                            == Column::RawFormatSegment(RawFormatSegmentColumn::Id)
                    });
            let asked = usize::try_from(u32::from(*column)).unwrap_or(usize::MAX);
            if key_pos == Some(asked) {
                let found = NodeService.keyed_id(syntax.file, *key).and_then(|id| {
                    NodeService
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
                    if self.segment_rows(&syntax, words, &mut read, numbered, rows)
                        == SyntaxCompleteness::Incomplete
                    {
                        whole = SyntaxCompleteness::Incomplete;
                    }
                }
                if whole == SyntaxCompleteness::Incomplete {
                    rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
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
        for numbered in NodeService.semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant)) {
            if self.segment_rows(&syntax, words, &mut read, numbered, rows)
                == SyntaxCompleteness::Incomplete
            {
                whole = SyntaxCompleteness::Incomplete;
            }
        }
        if whole == SyntaxCompleteness::Incomplete {
            rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
        }
        Fill::Written(FillExtent::Whole)
    }

    /// Fills `raw-format-field` for `file` into `rows`.
    pub(crate) fn fill_field(
        &self,
        file: &mut PythonFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary,
        rows: &mut impl Rows<RawFormatFieldRow>,
    ) {
        let memo = &mut file.model.words.get_mut().fixed;
        let syntax = file.syntax;
        let source = source_whole(&syntax);
        let mut whole = source;
        let tokens = &mut file.buffers.positions;
        let parses = &mut file.buffers.format_parses;
        tokens.clear();
        parses.clear();
        for Numbered { id, node } in
            NodeService.semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
        {
            if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
                continue;
            }
            self.raw_segments(&syntax, node, tokens, parses);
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
                        id: NodeService.node_cell(&syntax, id),
                        segment: NodeService.node_cell(&syntax, *token),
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
                        span: NodeService.span_at(&syntax, *token),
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
    }
}
