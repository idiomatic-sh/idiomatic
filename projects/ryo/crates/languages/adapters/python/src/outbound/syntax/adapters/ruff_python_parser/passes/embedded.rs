//! Embed the expressions of the strings the language reads as type expressions: parse each the way a string annotation is read,
//! write its expression as an embedded segment of the table with the walker of the file's own tree, and ask again for the
//! strings of those expressions.
use super::super::constants::RETAINED_WALK_NODE_CAP;
use super::super::types::{
    ByteIndex, Depth, EmbeddedDone, FutureAnnotations, ParsedString, TextAround, TokenIndex,
    WalkState,
};
use super::lexical;
use super::{RuffPasses, RuffReader};
use crate::domain::model::types::AnnotatedDeclarations;
use crate::domain::model_lexical::types::EmbeddedSite;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{WalkBuffers, WalkedTree};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use ruff_python_ast::visitor::source_order::SourceOrderVisitor as _;
use ruff_python_ast::{AnyNodeRef, ModExpression};
use ruff_text_size::{Ranged as _, TextRange, TextSize};
use ryo_language::Count;
use ryo_language::EmbeddedMapping;
use ryo_language::EmbeddedText;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::types::FieldRequest;

/// Drops a reusable buffer if its capacity exceeds `RETAINED_WALK_NODE_CAP`, otherwise clears it.
fn bound_vec<T>(mut buf: Vec<T>) -> Vec<T> {
    if buf.capacity() > RETAINED_WALK_NODE_CAP {
        Vec::new()
    } else {
        buf.clear();
        buf
    }
}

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

impl<I: Instruments, N, G: NodeServicePort, T: TreeRead, H>
    RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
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
            .get(usize::from(self.config.nodes.index_of(host)))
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
            let Ok(parsed) = ruff_python_parser::parse_string_annotation(raw_text, single) else {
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
        let Ok(parsed) = ruff_python_parser::parse_expression(decoded) else {
            return None;
        };
        Some(ParsedString {
            host,
            parsed,
            text: NameText::from(decoded),
            start: Offset::from(0),
            end: lexical::offset(ByteIndex(decoded.len())),
            mapping: EmbeddedMapping::WholeHost,
        })
    }
}

/// Finishes multi-round embedding by dropping `tree.nodes` and bounding temporary buffers so the
/// caller can drop the module's token stream before `FileColumns` finalization.
pub(in super::super) fn finish_embedded(
    tree: WalkedTree<'_>,
    open_ends: Vec<Offset>,
    hosts: crate::domain::string_annotations::types::HostPositions,
    embedded_rounds: Vec<Vec<ModExpression>>,
) -> EmbeddedDone {
    let node_count = Count::from(tree.parents.len());
    let WalkedTree {
        nodes,
        parents,
        ends,
        annotations,
        declarations,
        strings,
        imports,
        segments,
        completeness,
        ..
    } = tree;
    drop(nodes);
    EmbeddedDone {
        embedded_rounds,
        node_count,
        parents,
        ends,
        segments,
        annotations,
        declarations,
        completeness,
        buffers: WalkBuffers {
            parents: Vec::new(),
            ends: Vec::new(),
            strings: bound_vec(strings),
            imports: bound_vec(imports),
            segments: Vec::new(),
            open_ends: bound_vec(open_ends),
            hosts: crate::domain::string_annotations::types::HostPositions(bound_vec(hosts.0)),
        },
    }
}

/// Writes one batch of selected string annotations before the walk examines nested strings.
pub(in super::super) trait EmbeddedWriterServicePort<I: Instruments> {
    /// Writes the expression of one parsed string as an embedded segment of the table, its nodes after the tree's.
    fn write_segment<'p>(
        &mut self,

        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        texts: &mut Vec<NameText<'p>>,
        string: &ParsedString<'p>,
        emit_fields: FieldRequest,
    );

    /// Releases each token stream before parsing the next selected string.
    fn write_round<'p>(
        &mut self,

        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        hosts: &[Position],
        texts: &mut Vec<NameText<'p>>,
        emit_fields: FieldRequest,
    ) -> Vec<ModExpression>;
}

impl<I: Instruments, N: NodeFieldsServicePort, G: NodeServicePort, T: TreeRead, H>
    EmbeddedWriterServicePort<I> for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn write_segment<'p>(
        &mut self,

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
        let root = self.builder.embed(
            self.config.nodes.table_id(&tree.segments, string.host),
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
        let mut walker = self.with_write_state(WalkState {
            tokens,
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: std::mem::take(open_ends),
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations: FutureAnnotations(false),
            annotations_deferred: Flag::Lowered,
            declarations: AnnotatedDeclarations::Unbound,
            length: Offset::from(end_raw.saturating_sub(start_raw)),
            parents: std::mem::take(&mut tree.parents),
            subtree_ends: std::mem::take(&mut tree.ends),
            open: Vec::with_capacity(16),
            fields: crate::domain::node::types::ChildFields(Vec::with_capacity(
                if emit_fields == FieldRequest::Wanted {
                    32_usize
                } else {
                    0_usize
                },
            )),
            origin: string.start,
            host: Some(string.host),
            // Every string of a type expression stands where the language writes a type.
            annotating: Depth(1),
            literals: std::mem::take(&mut tree.strings),
            imports: std::mem::take(&mut tree.imports),
            emit_fields,
        });
        walker.visit_expr(parsed.expr());
        *open_ends = walker.state.ends;
        tree.parents = walker.state.parents;
        tree.ends = walker.state.subtree_ends;
        tree.strings = walker.state.literals;
        tree.imports = walker.state.imports;
        tree.segments.push(EmbeddedSite {
            host: string.host,
            first,
            root: root.0,
            mapping: string.mapping,
        });
        texts.push(string.text);
    }

    fn write_round<'p>(
        &mut self,

        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        hosts: &[Position],
        texts: &mut Vec<NameText<'p>>,
        emit_fields: FieldRequest,
    ) -> Vec<ModExpression> {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.write_round)
        )));
        let mut round_exprs = Vec::with_capacity(hosts.len());
        for &host in hosts {
            let Some(parsed) = self.parsed_string(tree, texts, host) else {
                continue;
            };
            self.write_segment(tree, open_ends, texts, &parsed, emit_fields);
            round_exprs.push(parsed.parsed.into_syntax());
        }
        self.config.instruments.leave(mark, &[]);
        round_exprs
    }
}
