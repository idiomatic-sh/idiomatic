//! Embed the expressions of the strings the language reads as type expressions: parse each the way a string annotation is read,
//! write its expression as an embedded segment of the table with the walker of the file's own tree, and ask again for the
//! strings of those expressions.
use super::super::types::{
    ByteIndex, Depth, FutureAnnotations, ParsedString, StringHost, WalkState,
};
use super::lexical;
use super::{RuffPasses, RuffReader};
use crate::domain::model::types::AnnotatedDeclarations;
use crate::domain::model_lexical::types::{EmbeddedSite, TypedTree};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::ChildFields;
use crate::domain::node::types::{TypedNodes, WalkBuffers};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use ruff_python_ast::visitor::source_order::SourceOrderVisitor as _;
use ruff_python_ast::{AnyNodeRef, ModExpression};
use ruff_text_size::{Ranged as _, TextRange, TextSize};
use ryo_language::EmbeddedMapping;
use ryo_language::EmbeddedText;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::types::FieldRequest;

impl<I: Instruments, N, G: NodeServicePort, T: TreeRead, H>
    RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    /// Resolve a selected literal while the semantic index is available. In-place
    /// annotations inherit the source of the surrounding parse, even inside decoded text.
    pub(super) fn string_host<'a>(
        &self,
        tree: TypedTree<'_, 'a>,
        origins: &[Option<Position>],
        source: NameText<'a>,
        host: Position,
    ) -> Option<StringHost<'a>> {
        let literal_at = |at| match tree.nodes.get(usize::from(self.config.nodes.index_of(at))) {
            Some(AnyNodeRef::ExprStringLiteral(literal)) => Some(*literal),
            _ => None,
        };
        let origin = tree
            .segments
            .partition_point(|segment| segment.first <= host)
            .checked_sub(1)
            .and_then(|index| origins.get(index).copied())
            .flatten();
        let text = match origin {
            Some(at) => NameText::from(literal_at(at)?.value.to_str()),
            None => source,
        };
        Some(StringHost {
            at: host,
            literal: literal_at(host)?,
            text,
            origin,
        })
    }

    /// Parse a single annotation in place when its written and decoded text agree.
    fn parsed_string<'p>(site: &StringHost<'p>) -> Option<ParsedString<'p>> {
        let StringHost {
            at: host,
            literal,
            text,
            origin,
        } = *site;
        let raw_text = <&str>::from(text);
        // A string that is no expression is embedded as none: the language reads it as the string it is.
        if let Some(single) = literal.as_single_part_string()
            && let Some(content) = raw_text.get(
                usize::from(single.content_range().start())
                    ..usize::from(single.content_range().end()),
            )
            && content == single.as_str()
        {
            let Ok(parsed) = ruff_python_parser::parse_string_annotation(raw_text, single) else {
                return None;
            };
            let (start, end) = (
                Offset::from(parsed.expr().start().to_u32()),
                Offset::from(parsed.expr().end().to_u32()),
            );
            let mapping = match origin {
                None => EmbeddedMapping::Exact(start),
                Some(_) => EmbeddedMapping::WholeHost,
            };
            return Some(ParsedString {
                host,
                origin,
                parsed,
                text,
                start,
                end,
                mapping,
            });
        }
        let decoded = literal.value.to_str();
        let Ok(parsed) = ruff_python_parser::parse_expression(decoded) else {
            return None;
        };
        Some(ParsedString {
            host,
            origin: Some(host),
            parsed,
            text: NameText::from(decoded),
            start: Offset::from(0),
            end: lexical::offset(ByteIndex(decoded.len())),
            mapping: EmbeddedMapping::WholeHost,
        })
    }
}

/// Writes one batch of selected string annotations before the walk examines nested strings.
pub(in super::super) trait EmbeddedWriterServicePort<I: Instruments> {
    /// Writes the expression of one parsed string as an embedded segment of the table, its nodes after the tree's.
    fn write_segment(
        &mut self,
        tree: &mut WalkBuffers,
        string: &ParsedString<'_>,
        emit_fields: FieldRequest,
    );

    /// Keep the syntax of each expression and release its tokens before the next parse.
    fn write_round(
        &mut self,
        tree: &mut WalkBuffers,
        hosts: &[StringHost<'_>],
        origins: &mut Vec<Option<Position>>,
        emit_fields: FieldRequest,
    ) -> Vec<ModExpression>;
}

impl<I: Instruments, N: NodeFieldsServicePort, G: NodeServicePort, T: TreeRead, H>
    EmbeddedWriterServicePort<I> for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn write_segment(
        &mut self,
        tree: &mut WalkBuffers,
        string: &ParsedString<'_>,
        emit_fields: FieldRequest,
    ) {
        let parsed = &string.parsed;
        let start_raw = u32::from(string.start);
        let end_raw = u32::from(string.end);
        let (from, to) = (
            usize::try_from(start_raw).unwrap_or(usize::MAX),
            usize::try_from(end_raw).unwrap_or(usize::MAX),
        );
        let written = NameText::from(<&str>::from(string.text).get(from..to).unwrap_or_default());
        let root = self.builder.embed(
            self.config.nodes.table_id(&tree.segments, string.host),
            EmbeddedText {
                text: written,
                mapping: string.mapping,
            },
        );
        let first = Position::from(u32::try_from(tree.parents.len()).unwrap_or(u32::MAX));
        let demand = self.builder.token_demand();
        self.builder.defer_tokens();
        let mut walker = self.with_write_state(WalkState {
            nodes: TypedNodes::default(),
            demand,
            buffers: tree,
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations: FutureAnnotations(false),
            annotations_deferred: Flag::Lowered,
            declarations: AnnotatedDeclarations::Unbound,
            length: Offset::from(end_raw.saturating_sub(start_raw)),
            open: Vec::with_capacity(16),
            fields: ChildFields(Vec::with_capacity(if emit_fields == FieldRequest::Wanted {
                32_usize
            } else {
                0_usize
            })),
            origin: string.start,
            host: Some(string.host),
            // Every string of a type expression stands where the language writes a type.
            annotating: Depth(1),
            emit_fields,
        });
        walker.visit_expr(parsed.expr());
        if demand == TokenDemand::WithTokens {
            // Surrounding parentheses and trivia are outside the embedded expression.
            let tokens = parsed.tokens().in_range(TextRange::new(
                TextSize::new(start_raw),
                TextSize::new(end_raw),
            ));
            walker.project_tokens(first, root.0, tokens);
        }
        tree.segments.push(EmbeddedSite {
            host: string.host,
            first,
            root: root.0,
            mapping: string.mapping,
        });
    }

    fn write_round(
        &mut self,
        tree: &mut WalkBuffers,
        hosts: &[StringHost<'_>],
        origins: &mut Vec<Option<Position>>,
        emit_fields: FieldRequest,
    ) -> Vec<ModExpression> {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.write_round)
        )));
        let mut expressions = Vec::with_capacity(hosts.len());
        for host in hosts {
            if let Some(string) = Self::parsed_string(host) {
                self.write_segment(tree, &string, emit_fields);
                origins.push(string.origin);
                expressions.push(string.parsed.into_syntax());
            }
        }
        self.config.instruments.leave(mark, &[]);
        expressions
    }
}
