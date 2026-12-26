//! Direct lexical token projection over sorted `sqlparser` lexemes.

use super::super::types::{NodeLink, SqlLexeme, SqlNode, SqlNodeRecord};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag};

/// Append direct lexical tokens owned by `node` (excluding tokens inside direct child nodes).
pub(in super::super) fn direct_tokens(
    node: SqlNode,
    nodes: &[SqlNodeRecord],
    lexemes: &[SqlLexeme],
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let Some(record) = nodes.get(usize::try_from(node.0).unwrap_or(usize::MAX)) else {
        return;
    };
    let owner_span = record.span;
    if owner_span.end <= owner_span.start {
        return;
    }

    let mut child_spans = Vec::new();
    let mut cursor = record.first_child;
    while let NodeLink::Node(child_id) = cursor {
        let Some(child_rec) = nodes.get(usize::try_from(child_id.0).unwrap_or(usize::MAX)) else {
            break;
        };
        if child_rec.span.end > child_rec.span.start {
            child_spans.push(child_rec.span);
        }
        cursor = child_rec.next_sibling;
    }

    let first_idx = lexemes.partition_point(|lex| lex.span.end <= owner_span.start);
    for lex in lexemes.get(first_idx..).unwrap_or_default() {
        if lex.span.start >= owner_span.end {
            break;
        }
        if lex.span.start < owner_span.start || lex.span.end > owner_span.end {
            continue;
        }
        if is_inside_any(lex.span, &child_spans) == Flag::Raised {
            continue;
        }
        let include = match selection {
            TokenSelection::All => Flag::Raised,
            TokenSelection::SignificantOnly => {
                if lex.significance == TokenSignificance::Significant {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            TokenSelection::Only(mask) => mask[lex.kind],
        };
        if include == Flag::Lowered {
            continue;
        }
        out.push(SyntaxToken {
            kind: lex.kind,
            field: FieldCode::NO_FIELD,
            span: lex.span,
            significance: lex.significance,
        });
    }
}

/// Return `Flag::Raised` when `span` falls inside any direct child span.
fn is_inside_any(span: ByteSpan, children: &[ByteSpan]) -> Flag {
    for &child in children {
        if span.start >= child.start && span.end <= child.end {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}
