//! Static raw-token reader binding; ordinary decoded format demand remains independent.

use crate::domain::format_syntax::interface::FormatSyntax as _;
use crate::domain::literal_facts::interface::LiteralFacts;

use crate::domain::model_names::interface::ModelNames;
use crate::domain::node::interface::NodeIdentity;
use crate::domain::node::interface::{NodeRows, NodeWords, SemanticNodes};
use crate::domain::raw_format::interface::{RawFormat, SegmentStream, WriteRawFields as _};
use crate::domain::raw_format::types::RawSegments;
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
pub(crate) struct RawFormatReader<'p, F, T, R, W, P> {
    /// Grammar selected by the walk.
    pub(crate) policy: &'p P,
    /// Syntax projections for the provider.
    pub(crate) nodes: &'p R,
    /// Fixed relation names.
    pub(crate) names: &'p W,
    /// Selected literal token reader.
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
    tokens: &'m mut Vec<ryo_language::Position>,
    /// Percent-format parse result per token body.
    parses: &'m mut Vec<Option<FormatParseResult>>,
}

impl<
    P: RawFormat,
    F,
    T: LiteralFacts,
    R: SemanticNodes + NodeWords + NodeRows + NodeIdentity,
    W: ModelNames,
> RawFormatReader<'_, F, T, R, W, P>
where
    F: FormatSyntaxPort,
{
    /// Collects string tokens of `node` and parses each token body with the injected port.
    fn raw_segments(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<ryo_language::Position>,
        parses: &mut Vec<Option<FormatParseResult>>,
    ) {
        parses.clear();
        self.literals.string_tokens(file, node, tokens);
        parses.extend(tokens.iter().map(|token| {
            let spelling = match ryo_language::TreeText::decoded_of(file.table, *token) {
                ryo_language::TokenText::Decoded(text) => text,
                ryo_language::TokenText::AsWritten => self.nodes.written(file, *token),
            };
            self.policy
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
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        read: &mut SegmentRead<'_>,
        Numbered { id, node }: Numbered<'_>,
        rows: &mut impl Rows<RawFormatSegmentRow>,
    ) -> SyntaxCompleteness {
        if !matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
            return SyntaxCompleteness::Complete;
        }
        self.raw_segments(syntax, node, read.tokens, read.parses);
        for (ordinal, (token, parsed)) in read.tokens.iter().zip(read.parses.iter()).enumerate() {
            let summary = self
                .policy
                .format()
                .summary_of(parsed.as_ref(), DynamicInput::NotObserved);
            let errors = self.policy.format().error_parts(parsed.as_ref());
            let mut buffer = [0_u8; 4];
            let character = match errors.character {
                Some(character) => &*character.0.encode_utf8(&mut buffer),
                None => NO_CHARACTER,
            };
            rows.write(RawFormatSegmentRow {
                id: self.nodes.node_cell(syntax, id),
                segment: self.nodes.node_cell(syntax, *token),
                segment_ordinal: ryo_language::Integer::from(
                    i64::try_from(ordinal).unwrap_or(i64::MAX),
                ),
                dialect: self.names.fixed_word(
                    words,
                    read.memo,
                    ryo_language::NameText::from(PERCENT_STRING),
                ),
                outcome: self.names.fixed_word(words, read.memo, summary.outcome),
                error_category: self.names.fixed_word(words, read.memo, errors.category),
                error_character: self
                    .nodes
                    .word(words, ryo_language::NameText::from(character)),
                error_index: errors.index,
                positional_consumption: ryo_language::Integer::from(
                    i64::try_from(summary.summary.positional_consumption.0).unwrap_or(i64::MAX),
                ),
                mapping_present: self
                    .policy
                    .format()
                    .property_flag(summary.summary.mapping_present),
                dynamic_width: self
                    .policy
                    .format()
                    .property_flag(summary.summary.dynamic_width),
                dynamic_precision: self
                    .policy
                    .format()
                    .property_flag(summary.summary.dynamic_precision),
                file: syntax.file,
                span: self.nodes.span_at(syntax, *token),
            });
        }
        self.policy.segments_whole(read.parses)
    }

    /// Fills `raw-format-segment`, supporting keyed fills by `RawFormatSegmentColumn::Id`.
    pub(crate) fn fill_segment(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
        >,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        demand: &Demand,
        rows: &mut impl Rows<RawFormatSegmentRow>,
    ) -> Fill {
        let syntax = file.syntax;
        let mut whole = self.policy.source_whole(&syntax);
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
                let found = self.nodes.keyed_id(syntax.file, *key).and_then(|id| {
                    self.nodes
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
        for numbered in self
            .nodes
            .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant))
        {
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
}

/// Each step borrows the buffers until the consumer requests the next literal.
struct RawStrings<'a, 'f, F, N, I, T, R, W, P> {
    /// Parser chosen when the provider was assembled.
    reader: RawFormatReader<'a, F, T, R, W, P>,
    /// Walked source whose token spellings the parser receives.
    syntax: &'a SyntaxFile<'f, I>,
    /// Unconsumed constants in semantic order.
    nodes: N,
    /// Scratch storage for the current literal.
    tokens: &'a mut Vec<ryo_language::Position>,
    /// Grammar answers in the same order as the tokens.
    parses: &'a mut Vec<Option<FormatParseResult>>,
}

impl<
    'f,
    F,
    N,
    P: RawFormat,
    R: SemanticNodes + NodeWords + NodeRows + NodeIdentity,
    W: ModelNames,
    T: LiteralFacts,
    I: ryo_language::Instruments,
> SegmentStream for RawStrings<'_, 'f, F, N, I, T, R, W, P>
where
    F: FormatSyntaxPort,
    N: Iterator<Item = Numbered<'f>>,
{
    fn next_segments(&mut self) -> Option<RawSegments<'_>> {
        let Numbered { id, node } = self
            .nodes
            .find(|item| matches!(item.node, AnyNodeRef::ExprStringLiteral(_)))?;
        self.reader
            .raw_segments(self.syntax, node, self.tokens, self.parses);
        Some(RawSegments {
            id,
            tokens: self.tokens,
            parses: self.parses,
        })
    }
}

/// Link the grammar and field projection to the worker that requested raw fields.
pub(crate) struct RawFieldReader<'p, F, P, W> {
    /// Selected fixed vocabulary.
    pub(crate) names: &'p W,
    /// Grammar selected by the walk.
    pub(crate) policy: &'p P,
    /// Injected percent-format grammar.
    pub(crate) port: &'p F,
}

impl<F, P: RawFormat, W: ModelNames> RawFieldReader<'_, F, P, W>
where
    F: FormatSyntaxPort,
{
    /// Reuse the file's scratch buffers without staging the parsed file.
    pub(crate) fn fill_field(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
        >,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<RawFormatFieldRow>,
    ) {
        let syntax = file.syntax;
        file.buffers.positions.clear();
        file.buffers.format_parses.clear();
        let strings = RawStrings {
            reader: RawFormatReader {
                policy: self.policy,
                port: self.port,
                literals: file.literals,
                nodes: file.nodes,
                names: self.names,
            },
            syntax: &syntax,
            nodes: file
                .nodes
                .semantic_nodes_of_kind(&syntax, Kind::Node(Node::Constant)),
            tokens: &mut file.buffers.positions,
            parses: &mut file.buffers.format_parses,
        };
        P::Writer::new(self.policy, strings).field_rows(
            &syntax,
            words,
            &mut file.model.words.get_mut().fixed,
            rows,
        );
    }
}
