//! Embed the expressions of the strings the language reads as type expressions: parse each the way a string annotation is read,
//! write its expression as an embedded segment of the table with the walker of the file's own tree, and ask again for the
//! strings of those expressions.
use super::super::lexical::service::offset;
use super::super::types::{
    ByteIndex, DeferredEmbed, DeferredText, Depth, FutureAnnotations, ParsedString, StringParse,
    TextAround, TokenIndex, Walker,
};
use crate::domain::model_lexical::types::EmbeddedSite;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::node::types::{WalkBuffers, Walked, WalkedTree};
use ruff_python_ast::visitor::source_order::SourceOrderVisitor as _;
use ruff_python_ast::{AnyNodeRef, Expr};
use ruff_python_parser::parse_expression;
use ruff_python_parser::typing::parse_type_annotation;
use ruff_text_size::{Ranged as _, TextRange, TextSize};
use ryo_language::{
    ByteSpan, EmbeddedMapping, EmbeddedText, FieldRequest, FileTreeWriter, Flag, NameText, Offset,
    Position, TreeWrite as _,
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

/// Parses the string at `host` as a type expression, the way the language reads a string annotation: in place when the string
/// is written plainly, from its decoded value when it has escapes or is written in parts. None when it is no expression.
fn parsed_string<'p>(
    tree: &WalkedTree<'p>,
    texts: &[NameText<'p>],
    host: Position,
) -> Option<ParsedString<'p>> {
    let AnyNodeRef::ExprStringLiteral(literal) = tree
        .nodes
        .get(usize::from(NodeService.index_of(host)))
        .copied()?
    else {
        return None;
    };
    let TextAround {
        text,
        mapping: inherited,
    } = text_around(tree, texts, host);
    // A string that is no expression is embedded as none: the language reads it as the string it is.
    let Ok(annotation) = parse_type_annotation(literal, <&str>::from(text)) else {
        return None;
    };
    if annotation.kind().is_simple() {
        let (start, end) = (
            Offset::from(annotation.expression().start().to_u32()),
            Offset::from(annotation.expression().end().to_u32()),
        );
        let mapping = match inherited {
            EmbeddedMapping::Exact(_) => EmbeddedMapping::Exact(start),
            EmbeddedMapping::WholeHost => EmbeddedMapping::WholeHost,
        };
        return Some(ParsedString {
            host,
            parsed: StringParse::InPlace(annotation),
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
        parsed: StringParse::Decoded(parsed),
        text: NameText::from(decoded),
        start: Offset::from(0),
        end: offset(ByteIndex(decoded.len())),
        mapping: EmbeddedMapping::WholeHost,
    })
}

/// Writes the expression of one parsed string as an embedded segment of the table, its nodes after the tree's.
fn write_segment<'q>(
    builder: &mut FileTreeWriter<'_>,
    tree: &mut WalkedTree<'q>,
    open_ends: &mut Vec<Offset>,
    texts: &mut Vec<NameText<'q>>,
    string: &'q ParsedString<'q>,
    emit_fields: FieldRequest,
) {
    let parsed = match &string.parsed {
        StringParse::InPlace(annotation) => annotation.parsed(),
        StringParse::Decoded(parsed) => parsed,
    };
    let start_raw = u32::from(string.start);
    let end_raw = u32::from(string.end);
    let (from, to) = (
        usize::try_from(start_raw).unwrap_or(usize::MAX),
        usize::try_from(end_raw).unwrap_or(usize::MAX),
    );
    let written = NameText::from(<&str>::from(string.text).get(from..to).unwrap_or_default());
    let root = builder.embed(
        NodeService.table_id(&tree.segments, string.host),
        EmbeddedText {
            text: written,
            mapping: string.mapping,
        },
    );
    let first = Position::from(u32::try_from(tree.nodes.len()).unwrap_or(u32::MAX));
    // The parentheses and the trivia around the expression are outside it: only the tokens of its range are its own.
    let tokens = parsed.tokens().in_range(TextRange::new(
        TextSize::new(start_raw),
        TextSize::new(end_raw),
    ));
    open_ends.clear();
    let mut walker = Walker {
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
        nodes: std::mem::take(&mut tree.nodes),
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
    tree.nodes = walker.nodes;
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

/// Whether an annotation text is simple enough to reparse as a standalone expression without
/// keeping the outer module AST alive (no nested quotes or line breaks).
fn is_standalone_text(written: NameText<'_>) -> Flag {
    if <&str>::from(written)
        .bytes()
        .any(|byte| matches!(byte, b'\'' | b'"' | b'\n' | b'\r'))
    {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Validates and extracts round-1 string annotation embeds for syntax-only walks so the module AST
/// can be dropped before calling `builder.embed(...)`. Returns `None` if any annotation contains
/// nested quotes, line breaks, or paren-dependent expression forms requiring multi-round embedding.
pub(crate) fn plan_deferred_embeds(
    tree: &WalkedTree<'_>,
    hosts: &[Position],
) -> Option<Vec<DeferredEmbed>> {
    let mut deferred = Vec::with_capacity(hosts.len());
    let text = <&str>::from(tree.text);
    for &host in hosts {
        let Some(AnyNodeRef::ExprStringLiteral(literal)) = tree
            .nodes
            .get(usize::from(NodeService.index_of(host)))
            .copied()
        else {
            continue;
        };
        let Ok(annotation) = parse_type_annotation(literal, text) else {
            continue;
        };
        let host_table_id = NodeService.table_id(&tree.segments, host);
        if annotation.kind().is_simple() {
            if matches!(
                annotation.expression(),
                Expr::Starred(_) | Expr::Yield(_) | Expr::YieldFrom(_) | Expr::Named(_)
            ) {
                return None;
            }
            let start = Offset::from(annotation.expression().start().to_u32());
            let end = Offset::from(annotation.expression().end().to_u32());
            let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
            let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
            let written = text.get(from..to)?;
            if is_standalone_text(NameText::from(written)) == Flag::Lowered {
                return None;
            }
            deferred.push(DeferredEmbed {
                host_table_id,
                source_span: Some(ByteSpan { start, end }),
                owned_text: None,
                mapping: EmbeddedMapping::Exact(start),
            });
        } else {
            let decoded = literal.value.to_str();
            if is_standalone_text(NameText::from(decoded)) == Flag::Lowered {
                return None;
            }
            if parse_expression(decoded).is_err() {
                continue;
            }
            deferred.push(DeferredEmbed {
                host_table_id,
                source_span: None,
                owned_text: Some(DeferredText(decoded.to_owned())),
                mapping: EmbeddedMapping::WholeHost,
            });
        }
    }
    Some(deferred)
}

/// Parses and writes each planned simple string annotation one at a time after the module AST has
/// been dropped, dropping each tiny expression parse immediately after writing its segment.
pub(crate) fn write_deferred_embeds(
    builder: &mut FileTreeWriter<'_>,
    source_text: NameText<'_>,
    deferred: &[DeferredEmbed],
    open_ends: &mut Vec<Offset>,
    emit_fields: FieldRequest,
) {
    let source_str = <&str>::from(source_text);
    let mut parents = Vec::new();
    let mut subtree_ends = Vec::new();
    let mut literals = Vec::new();
    let mut imports = Vec::new();
    for item in deferred {
        let written = match (item.source_span, item.owned_text.as_ref()) {
            (Some(span), _) => {
                let from = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
                let to = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
                source_str.get(from..to).unwrap_or_default()
            }
            (None, Some(decoded)) => decoded.0.as_str(),
            (None, None) => continue,
        };
        let Ok(parsed_expr) = parse_expression(written) else {
            continue;
        };
        let _root = builder.embed(
            item.host_table_id,
            EmbeddedText {
                text: NameText::from(written),
                mapping: item.mapping,
            },
        );
        let end_raw = u32::try_from(written.len()).unwrap_or(u32::MAX);
        let tokens = parsed_expr
            .tokens()
            .in_range(TextRange::new(TextSize::new(0), TextSize::new(end_raw)));
        open_ends.clear();
        parents.clear();
        subtree_ends.clear();
        literals.clear();
        imports.clear();
        let mut walker = Walker {
            builder,
            tokens,
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: std::mem::take(open_ends),
            strings: Vec::new(),
            parsed_tokens: parsed_expr.tokens(),
            refused: Vec::new(),
            future_annotations: FutureAnnotations(false),
            annotations_deferred: Flag::Lowered,
            declarations: crate::domain::model::types::AnnotatedDeclarations::Unbound,
            length: Offset::from(end_raw),
            nodes: Vec::new(),
            parents: std::mem::take(&mut parents),
            subtree_ends: std::mem::take(&mut subtree_ends),
            open: Vec::new(),
            fields: Vec::new(),
            origin: Offset::from(0),
            host: Some(item.host_table_id),
            annotating: Depth(1),
            literals: std::mem::take(&mut literals),
            imports: std::mem::take(&mut imports),
            emit_fields,
        };
        walker.visit_expr(parsed_expr.expr());
        *open_ends = walker.ends;
        parents = walker.parents;
        subtree_ends = walker.subtree_ends;
        literals = walker.literals;
        imports = walker.imports;
    }
}

/// Continues multi-round embedding using an already-populated `hosts` list for the current round.
pub(crate) fn embedded_with_hosts<'p, F>(
    builder: &mut FileTreeWriter<'_>,
    mut tree: WalkedTree<'p>,
    mut open_ends: Vec<Offset>,
    mut hosts: Vec<Position>,
    texts: Vec<NameText<'p>>,
    emit_fields: FieldRequest,
    read: &mut F,
) -> WalkBuffers
where
    F: FnMut(Walked<'_, '_, '_>, &mut Vec<Position>),
{
    tree.strings.clear();
    let parsed: Vec<ParsedString<'p>> = hosts
        .iter()
        .filter_map(|host| parsed_string(&tree, &texts, *host))
        .collect();
    if parsed.is_empty() {
        read(Walked::Whole(builder, &mut tree), &mut hosts);
        return WalkBuffers {
            parents: tree.parents,
            ends: tree.ends,
            strings: tree.strings,
            imports: tree.imports,
            segments: tree.segments,
            open_ends,
            hosts,
        };
    }
    let mut tree: WalkedTree<'_> = tree;
    let mut texts: Vec<NameText<'_>> = texts;
    for string in &parsed {
        write_segment(
            builder,
            &mut tree,
            &mut open_ends,
            &mut texts,
            string,
            emit_fields,
        );
    }
    embedded(builder, tree, open_ends, hosts, texts, emit_fields, read)
}

/// Asks `read` which of the strings the walk met since it last asked are type expressions, embeds the expression of each,
/// and asks again for the strings of those expressions; lends the tree once none is one. The parses of one round live in this
/// call, so the tree a later round lends still reads them.
pub(crate) fn embedded<'p, F>(
    builder: &mut FileTreeWriter<'_>,
    tree: WalkedTree<'p>,
    open_ends: Vec<Offset>,
    mut hosts: Vec<Position>,
    texts: Vec<NameText<'p>>,
    emit_fields: FieldRequest,
    read: &mut F,
) -> WalkBuffers
where
    F: FnMut(Walked<'_, '_, '_>, &mut Vec<Position>),
{
    hosts.clear();
    read(Walked::Strings(&tree), &mut hosts);
    embedded_with_hosts(builder, tree, open_ends, hosts, texts, emit_fields, read)
}
