//! Embed the expressions of the strings the language reads as type expressions: parse each the way a string annotation is read,
//! write its expression as an embedded segment of the table with the walker of the file's own tree, and ask again for the
//! strings of those expressions.

use super::super::types::{ByteIndex, ParsedString, TextAround};
use super::super::writer::service::SegmentWriter;
use crate::domain::node_projection::interface::NodePositions;
use crate::domain::node_projection::types::WalkedTree;

use ruff_python_ast::{AnyNodeRef, ModExpression};
use ruff_python_parser::{parse_expression, parse_string_annotation};
use ruff_text_size::Ranged as _;
use ryo_language::{EmbeddedMapping, FieldRequest, FileTreeWriter, NameText, Offset, Position};

/// The text the offsets of the nodes of the string at `host` are of, and how its bytes map to the file's: the file's own text
/// for a string of the file's own tree and of an expression read in place, the decoded value of the string that holds it
/// otherwise.
fn text_around<'p>(
    tree: &WalkedTree<'p>,
    texts: &[NameText<'p>],
    host: Position,
) -> TextAround<'p> {
    let after = tree
        .segments
        .partition_point(|segment| segment.first <= host);
    let around = after.checked_sub(1).and_then(|within| {
        Some(TextAround {
            text: texts.get(within).copied()?,
            mapping: tree.segments.get(within)?.mapping,
        })
    });
    match around {
        Some(TextAround {
            text,
            mapping: EmbeddedMapping::WholeHost,
        }) => TextAround {
            text,
            mapping: EmbeddedMapping::WholeHost,
        },
        Some(TextAround {
            mapping: EmbeddedMapping::Exact(_),
            ..
        })
        | None => TextAround {
            text: tree.text,
            mapping: EmbeddedMapping::Exact(Offset::from(0)),
        },
    }
}

/// Writes one batch of selected string annotations before the walk examines nested strings.
pub(in super::super) trait EmbeddedWriter<I: ryo_language::Instruments> {
    /// Releases each token stream before parsing the next selected string.
    fn write_round<'p>(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        hosts: &[Position],
        texts: &mut Vec<NameText<'p>>,
        emit_fields: FieldRequest,
    ) -> Vec<ModExpression>;
}

/// Configured embedded pass of the native Python parser.
pub(in super::super) struct EmbeddedService<I, W, T> {
    /// Locate the host in the current round.
    nodes: std::sync::Arc<T>,
    /// Writer shared with the host module.
    writer: std::sync::Arc<W>,
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<I: ryo_language::Instruments, W: SegmentWriter<I>, T: NodePositions> EmbeddedService<I, W, T> {
    /// Bind this pass once for the provider.
    pub(in super::super) const fn new(
        nodes: std::sync::Arc<T>,
        writer: std::sync::Arc<W>,
        instruments: I,
    ) -> Self {
        Self {
            nodes,
            writer,
            instruments,
        }
    }
    /// Parses the string at `host` as a type expression, the way the language reads a string annotation: in place when the string
    /// is written plainly, from its decoded value when it has escapes or is written in parts. None when it is no expression.
    fn parsed_string<'p>(
        &self,
        tree: &WalkedTree<'p>,
        texts: &[NameText<'p>],
        host: Position,
    ) -> Option<ParsedString<'p>> {
        let AnyNodeRef::ExprStringLiteral(literal) = tree
            .nodes
            .get(usize::from(self.nodes.index_of(host)))
            .copied()?
        else {
            return None;
        };
        let TextAround {
            text,
            mapping: inherited,
        } = text_around(tree, texts, host);
        let raw_text = <&str>::from(text);
        // A string that is no expression is embedded as none: the language reads it as the string it is.
        if let Some(single) = literal.as_single_part_string()
            && let Some(content) = raw_text.get(
                usize::from(single.content_range().start())
                    ..usize::from(single.content_range().end()),
            )
            && content == single.as_str()
        {
            let Ok(parsed) = parse_string_annotation(raw_text, single) else {
                return None;
            };
            let (start, end) = (
                Offset::from(parsed.expr().start().to_u32()),
                Offset::from(parsed.expr().end().to_u32()),
            );
            let mapping = match inherited {
                EmbeddedMapping::Exact(_) => EmbeddedMapping::Exact(start),
                EmbeddedMapping::WholeHost => EmbeddedMapping::WholeHost,
            };
            return Some(ParsedString {
                host,
                parsed,
                text,
                start,
                end,
                mapping,
            });
        }
        let decoded = literal.value.to_str();
        let Ok(parsed) = parse_expression(decoded) else {
            return None;
        };
        Some(ParsedString {
            host,
            parsed,
            text: NameText::from(decoded),
            start: Offset::from(0),
            end: Offset::from(ByteIndex(decoded.len())),
            mapping: EmbeddedMapping::WholeHost,
        })
    }
}
impl<I: ryo_language::Instruments, W: SegmentWriter<I>, T: NodePositions> EmbeddedWriter<I>
    for EmbeddedService<I, W, T>
{
    fn write_round<'p>(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        hosts: &[Position],
        texts: &mut Vec<NameText<'p>>,
        emit_fields: FieldRequest,
    ) -> Vec<ModExpression> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.write_round)
            )));
        let mut round_exprs = Vec::with_capacity(hosts.len());
        for &host in hosts {
            let Some(parsed) = self.parsed_string(tree, texts, host) else {
                continue;
            };
            self.writer
                .write_segment(builder, tree, open_ends, texts, &parsed, emit_fields);
            round_exprs.push(parsed.parsed.into_syntax());
        }
        self.instruments.leave(mark, &[]);
        round_exprs
    }
}
