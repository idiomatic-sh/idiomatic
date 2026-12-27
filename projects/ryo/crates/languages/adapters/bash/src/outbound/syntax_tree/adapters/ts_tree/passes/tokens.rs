//! Direct lexical token and whitespace-trivia projection for `tree-sitter-bash` nodes.

use super::super::schemas;
use super::super::types::{GrammarTables, LeafToken};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits};
use tree_sitter::{Node as TsNode, Tree};

/// Test whether `selection` accepts a token with `kind` and `significance`.
fn accepts(selection: TokenSelection, kind: KindBits, significance: TokenSignificance) -> Flag {
    match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => match significance {
            TokenSignificance::Significant => Flag::Raised,
            TokenSignificance::Trivia => Flag::Lowered,
        },
        TokenSelection::Only(mask) => mask[kind],
    }
}

/// Stateful sink emitting direct lexical and whitespace-trivia tokens for one Bash node.
struct TokenEmitter<'a> {
    /// Vocabulary kind bits for whitespace trivia.
    ws_kind: KindBits,
    /// Caller's token selection filter.
    selection: TokenSelection,
    /// Output token buffer.
    out: &'a mut Vec<SyntaxToken>,
}

impl TokenEmitter<'_> {
    /// Emit a whitespace trivia gap `start..end` when non-empty and selected.
    fn push_whitespace_gap(&mut self, start: usize, end: usize) {
        if start < end
            && accepts(self.selection, self.ws_kind, TokenSignificance::Trivia) == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind: self.ws_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: schemas::to_offset(start),
                    end: schemas::to_offset(end),
                },
                significance: TokenSignificance::Trivia,
            });
        }
    }
}

/// Append direct lexical tokens and trivia owned by `raw` matching `selection`.
pub(in super::super) fn push_node_tokens(
    raw: TsNode<'_>,
    tables: &GrammarTables,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    if schemas::is_leaf(tables, raw.kind_id()) == Flag::Raised || raw.child_count() == 0_usize {
        if let LeafToken::Present(tok_kind) = schemas::leaf_token(tables, raw.kind_id())
            && accepts(selection, tok_kind, TokenSignificance::Significant) == Flag::Raised
        {
            out.push(SyntaxToken {
                kind: tok_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: schemas::to_offset(raw.start_byte()),
                    end: schemas::to_offset(raw.end_byte()),
                },
                significance: TokenSignificance::Significant,
            });
        }
        return;
    }

    let mut emitter = TokenEmitter {
        ws_kind,
        selection,
        out,
    };
    let mut cursor = raw.walk();
    let mut prev_end = raw.start_byte();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            let child_start = child.start_byte();
            let child_end = child.end_byte();
            emitter.push_whitespace_gap(prev_end, child_start);
            let kind_id = child.kind_id();
            if schemas::is_ast(tables, kind_id) == Flag::Lowered {
                let tok_kind = schemas::kind_bits(tables, kind_id);
                let significance = if schemas::is_trivia(tables, kind_id) == Flag::Raised {
                    TokenSignificance::Trivia
                } else {
                    TokenSignificance::Significant
                };
                if accepts(selection, tok_kind, significance) == Flag::Raised {
                    let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                        schemas::field_code(tables, raw_id.get())
                    });
                    emitter.out.push(SyntaxToken {
                        kind: tok_kind,
                        field,
                        span: ByteSpan {
                            start: schemas::to_offset(child_start),
                            end: schemas::to_offset(child_end),
                        },
                        significance,
                    });
                }
            }
            if child_end > prev_end {
                prev_end = child_end;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    emitter.push_whitespace_gap(prev_end, raw.end_byte());
}

/// Compute the exact set of lexical token kinds present anywhere in `tree`.
pub(in super::super) fn collect_token_kinds(tree: &Tree, tables: &GrammarTables) -> KindMask {
    let mut mask = KindMask::EMPTY;
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let mut cursor = tree.root_node().walk();
    let mut prev_ends = Vec::with_capacity(32_usize);
    let mut ascending = Flag::Lowered;
    loop {
        if ascending == Flag::Lowered {
            let node = cursor.node();
            let start = node.start_byte();
            let end = node.end_byte();
            if let Some(prev_end) = prev_ends.last_mut() {
                if *prev_end < start {
                    mask.extend([ws_kind]);
                }
                if end > *prev_end {
                    *prev_end = end;
                }
            }
            let kind_id = node.kind_id();
            if schemas::is_ast(tables, kind_id) == Flag::Lowered {
                mask.extend([schemas::kind_bits(tables, kind_id)]);
                ascending = Flag::Raised;
            } else if schemas::is_leaf(tables, kind_id) == Flag::Raised
                || node.child_count() == 0_usize
            {
                if let LeafToken::Present(tok_kind) = schemas::leaf_token(tables, kind_id) {
                    mask.extend([tok_kind]);
                }
                ascending = Flag::Raised;
            } else if cursor.goto_first_child() {
                prev_ends.push(start);
                continue;
            } else {
                ascending = Flag::Raised;
            }
        }
        if cursor.goto_next_sibling() {
            ascending = Flag::Lowered;
        } else if cursor.goto_parent() {
            if let Some(last_end) = prev_ends.pop()
                && last_end < cursor.node().end_byte()
            {
                mask.extend([ws_kind]);
            }
        } else {
            break;
        }
    }
    mask
}
