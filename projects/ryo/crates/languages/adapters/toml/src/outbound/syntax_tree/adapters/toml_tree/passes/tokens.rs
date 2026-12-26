//! Lexical token projection and lazy TOML `#` comment collection.

use super::super::schemas;
use super::super::types::{NodeLink, SourceText, TomlNodeId, TomlTreeArena};
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use toml_parser::Source;
use toml_parser::lexer::TokenKind;

/// Collect direct lexical tokens owned by `node_id` (excluding tokens inside direct child AST nodes).
pub(in super::super) fn direct_tokens(
    arena: &TomlTreeArena,
    node_id: TomlNodeId,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let Some(node) = arena.nodes.get(usize::try_from(node_id.0).unwrap_or(0_usize)) else {
        return;
    };
    let owner_span = node.span;
    let mut child_spans: Vec<ByteSpan> = Vec::new();
    let mut cursor = node.first_child;
    while let NodeLink::Node(child_id) = cursor {
        if let Some(child) = arena
            .nodes
            .get(usize::try_from(child_id.0).unwrap_or(0_usize))
        {
            child_spans.push(child.span);
            cursor = child.next_sibling;
        } else {
            break;
        }
    }
    let first_idx = arena
        .tokens
        .partition_point(|tok| tok.span.end <= owner_span.start);
    for tok in arena.tokens.get(first_idx..).unwrap_or_default() {
        if tok.span.start >= owner_span.end {
            break;
        }
        if is_inside_any(tok.span, &child_spans) == Flag::Raised {
            continue;
        }
        let include = match selection {
            TokenSelection::All => Flag::Raised,
            TokenSelection::SignificantOnly => {
                if tok.significance == TokenSignificance::Significant {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            TokenSelection::Only(mask) => mask[tok.kind],
        };
        if include == Flag::Lowered {
            continue;
        }
        out.push(SyntaxToken {
            kind: tok.kind,
            field: FieldCode::NO_FIELD,
            span: tok.span,
            significance: tok.significance,
        });
    }
}

/// Return `Flag::Raised` when `span` falls inside any direct child AST span.
fn is_inside_any(span: ByteSpan, children: &[ByteSpan]) -> Flag {
    let idx = children.partition_point(|child| child.end <= span.start);
    if children
        .get(idx)
        .is_some_and(|child| span.start >= child.start && span.end <= child.end)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lazily scan TOML `#` line comments in byte order using `toml_parser::Source::lex`.
pub(in super::super) fn collect_comments(
    source: SourceText<'_>,
    bom: Offset,
) -> Box<[RawComment]> {
    let mut out = Vec::new();
    let parser_src = Source::new(source.0);
    for token in parser_src.lex() {
        if token.kind() == TokenKind::Comment {
            let span = token.span();
            let body_start = span.start().saturating_add(1_usize).min(span.end());
            out.push(RawComment {
                span: ByteSpan {
                    start: schemas::to_offset(span.start(), bom),
                    end: schemas::to_offset(span.end(), bom),
                },
                body: ByteSpan {
                    start: schemas::to_offset(body_start, bom),
                    end: schemas::to_offset(span.end(), bom),
                },
            });
        }
    }
    out.into_boxed_slice()
}
