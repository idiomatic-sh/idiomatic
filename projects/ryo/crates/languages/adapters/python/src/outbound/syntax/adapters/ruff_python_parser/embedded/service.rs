//! Embed the expressions of the strings the language reads as type expressions: parse each the way a string annotation is read,
//! write its expression as an embedded segment of the table with the walker of the file's own tree, and ask again for the
//! strings of those expressions.

use super::super::types::{
    ByteIndex, Depth, FutureAnnotations, ParsedString, TextAround, TokenIndex, Walker,
};
use crate::domain::model_lexical::types::EmbeddedSite;
use crate::domain::node::interface::{NodeIdentity, NodeTraversal};
use crate::domain::node::types::WalkedTree;
use ruff_python_ast::visitor::source_order::SourceOrderVisitor as _;
use ruff_python_ast::{AnyNodeRef, ModExpression};
use ruff_python_parser::{parse_expression, parse_string_annotation};
use ruff_text_size::{Ranged as _, TextRange, TextSize};
use ryo_language::{
    EmbeddedMapping, EmbeddedText, FieldRequest, FileTreeWriter, Flag, NameText, Offset, Position,
    TreeWrite as _,
};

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
pub(in super::super) struct EmbeddedService<I, N, T> {
    /// Node traversal and segment identity.
    nodes: T,
    /// Shared projection for host and embedded expressions.
    node_fields: std::sync::Arc<N>,
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_fields::interface::NodeFields,
    T: NodeTraversal + NodeIdentity,
> EmbeddedService<I, N, T>
{
    /// Bind this pass once for the provider.
    pub(in super::super) const fn new(
        nodes: T,
        node_fields: std::sync::Arc<N>,
        instruments: I,
    ) -> Self {
        Self {
            nodes,
            node_fields,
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

    /// Append one segment with the same projection as the host module.
    fn write_segment<'p>(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        texts: &mut Vec<NameText<'p>>,
        string: &ParsedString<'p>,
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
        let root = builder.embed(
            self.nodes.table_id(&tree.segments, string.host),
            EmbeddedText {
                text: written,
                mapping: string.mapping,
            },
        );
        let first = Position::from(u32::try_from(tree.parents.len()).unwrap_or(u32::MAX));
        // The parentheses and the trivia around the expression are outside it: only the tokens of its range are its own.
        let tokens = parsed.tokens().in_range(TextRange::new(
            TextSize::new(start_raw),
            TextSize::new(end_raw),
        ));
        open_ends.clear();
        let mut walker = Walker {
            node_fields: self.node_fields.as_ref(),
            nodes: &self.nodes,
            builder,
            tokens,
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: std::mem::take(open_ends),
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations: FutureAnnotations(false),
            annotations_deferred: Flag::Lowered,
            declarations: crate::domain::model::types::AnnotatedDeclarations::Unbound,
            length: Offset::from(end_raw.saturating_sub(start_raw)),
            parents: std::mem::take(&mut tree.parents),
            subtree_ends: std::mem::take(&mut tree.ends),
            open: Vec::with_capacity(16),
            fields: Vec::with_capacity(if emit_fields == FieldRequest::Wanted {
                32_usize
            } else {
                0_usize
            }),
            origin: string.start,
            host: Some(string.host),
            // Every string of a type expression stands where the language writes a type.
            annotating: Depth(1),
            literals: std::mem::take(&mut tree.strings),
            imports: std::mem::take(&mut tree.imports),
            emit_fields,
        };
        walker.visit_expr(parsed.expr());
        *open_ends = walker.ends;
        tree.parents = walker.parents;
        tree.ends = walker.subtree_ends;
        tree.strings = walker.literals;
        tree.imports = walker.imports;
        tree.segments.push(EmbeddedSite {
            host: string.host,
            first,
            root: root.0,
            mapping: string.mapping,
        });
        texts.push(string.text);
    }
}
impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_fields::interface::NodeFields,
    T: NodeTraversal + NodeIdentity,
> EmbeddedWriter<I> for EmbeddedService<I, N, T>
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
            self.write_segment(builder, tree, open_ends, texts, &parsed, emit_fields);
            round_exprs.push(parsed.parsed.into_syntax());
        }
        self.instruments.leave(mark, &[]);
        round_exprs
    }
}
