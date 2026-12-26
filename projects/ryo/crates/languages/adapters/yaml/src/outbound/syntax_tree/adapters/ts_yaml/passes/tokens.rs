//! Lexical token projection, `KindMask` collection, and lazy `#` comment scanning for YAML.

use super::super::schemas;
use super::super::types::{MappedNode, SourceText, YamlGrammarTables};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use tree_sitter::Node as TsNode;

/// Build the exact `KindMask` of lexical tokens present in `root`.
pub(in super::super) fn collect_token_kinds(
    root: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> KindMask {
    let mut mask = KindMask::default();
    if source.0.bytes().any(|byte| byte.is_ascii_whitespace()) {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Ws))]);
    }
    let comment_id = tables.comment_kind_id.0;
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let raw_id = node.kind_id();
        if raw_id == comment_id {
            mask.extend([syntax_types::kind_bits(Kind::Token(Token::Comment))]);
            continue;
        }
        if !node.is_named() {
            let tok = tables
                .token_by_id
                .get(usize::from(raw_id))
                .copied()
                .unwrap_or(Token::PunctLex);
            mask.extend([syntax_types::kind_bits(Kind::Token(tok))]);
            continue;
        }
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                stack.push(cursor.node());
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }
    mask
}

/// Append direct lexical tokens owned by `node` (excluding tokens inside direct child AST nodes).
pub(in super::super) fn direct_tokens(
    node: TsNode<'_>,
    bom: Offset,
    tables: &YamlGrammarTables,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let comment_id = tables.comment_kind_id.0;
    let mut cursor = node.walk();
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        let raw_id = child.kind_id();
        let is_comment = raw_id == comment_id;
        if is_comment || matches!(schemas::kind_of(child, tables), MappedNode::NotNode) {
            let tok = tables
                .token_by_id
                .get(usize::from(raw_id))
                .copied()
                .unwrap_or(Token::PunctLex);
            let kind = syntax_types::kind_bits(Kind::Token(tok));
            let significance = if is_comment {
                TokenSignificance::Trivia
            } else {
                TokenSignificance::Significant
            };
            let include = match selection {
                TokenSelection::All => Flag::Raised,
                TokenSelection::SignificantOnly => {
                    if significance == TokenSignificance::Significant {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                TokenSelection::Only(mask) => mask[kind],
            };
            if include == Flag::Raised {
                out.push(SyntaxToken {
                    kind,
                    field: FieldCode::NO_FIELD,
                    span: ByteSpan {
                        start: schemas::to_offset(child.start_byte(), bom),
                        end: schemas::to_offset(child.end_byte(), bom),
                    },
                    significance,
                });
            }
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Collect all `#` comments in byte order with the leading `#` stripped from `body`.
pub(in super::super) fn collect_comments(
    root: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    tables: &YamlGrammarTables,
) -> Box<[RawComment]> {
    let comment_id = tables.comment_kind_id.0;
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind_id() == comment_id {
            let start = node.start_byte();
            let end = node.end_byte();
            let raw = source.0.get(start..end).unwrap_or_default();
            let body_start = if raw.starts_with('#') {
                start.saturating_add(1_usize)
            } else {
                start
            };
            out.push(RawComment {
                span: ByteSpan {
                    start: schemas::to_offset(start, bom),
                    end: schemas::to_offset(end, bom),
                },
                body: ByteSpan {
                    start: schemas::to_offset(body_start, bom),
                    end: schemas::to_offset(end, bom),
                },
            });
            continue;
        }
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            let base = stack.len();
            loop {
                stack.push(cursor.node());
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
            if let Some(pushed) = stack.get_mut(base..) {
                pushed.reverse();
            }
        }
    }
    out.into_boxed_slice()
}
