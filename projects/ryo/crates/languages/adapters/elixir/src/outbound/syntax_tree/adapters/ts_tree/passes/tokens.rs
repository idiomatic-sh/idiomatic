//! Direct lexical token and whitespace-trivia projection for `tree-sitter-elixir` nodes.

use super::super::schemas;
use super::super::types::{ExGrammarTables, ExLeafToken};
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

/// Closed result of testing whether a non-empty whitespace trivia gap is selected.
enum WhitespaceGap {
    /// Gap is empty or excluded by the active token selection.
    Absent,
    /// Selected whitespace trivia token covering the gap.
    Token(SyntaxToken),
}

/// Build a whitespace trivia token for `start..end` when non-empty and selected.
fn whitespace_gap(
    start: usize,
    end: usize,
    ws_kind: KindBits,
    selection: TokenSelection,
) -> WhitespaceGap {
    if start < end && accepts(selection, ws_kind, TokenSignificance::Trivia) == Flag::Raised {
        WhitespaceGap::Token(SyntaxToken {
            kind: ws_kind,
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: schemas::to_offset(start),
                end: schemas::to_offset(end),
            },
            significance: TokenSignificance::Trivia,
        })
    } else {
        WhitespaceGap::Absent
    }
}

/// Append direct lexical tokens and trivia owned by `raw` matching `selection`.
pub(in super::super) fn push_node_tokens(
    raw: TsNode<'_>,
    tables: &ExGrammarTables,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    if tables.is_leaf(raw.kind_id()) == Flag::Raised {
        if let ExLeafToken::Present(tok_kind) = tables.leaf_token(raw.kind_id())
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

    let mut cursor = raw.walk();
    let mut prev_end = raw.start_byte();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            let child_start = child.start_byte();
            let child_end = child.end_byte();
            if let WhitespaceGap::Token(tok) =
                whitespace_gap(prev_end, child_start, ws_kind, selection)
            {
                out.push(tok);
            }
            let kind_id = child.kind_id();
            if tables.is_ast(kind_id) == Flag::Lowered {
                let tok_kind = tables.kind_bits(kind_id);
                let significance = if tables.is_trivia(kind_id) == Flag::Raised {
                    TokenSignificance::Trivia
                } else {
                    TokenSignificance::Significant
                };
                if accepts(selection, tok_kind, significance) == Flag::Raised {
                    let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                        tables.field_code(raw_id.get())
                    });
                    out.push(SyntaxToken {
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
    if let WhitespaceGap::Token(tok) = whitespace_gap(prev_end, raw.end_byte(), ws_kind, selection)
    {
        out.push(tok);
    }
}

/// Cohesive iterative scanner collecting the exact set of lexical token kinds in a syntax tree.
struct TokenKindScanner<'ast, 'a> {
    /// Precomputed grammar tables.
    tables: &'a ExGrammarTables,
    /// Precomputed whitespace trivia kind.
    ws_kind: KindBits,
    /// Accumulated token-kind bitset.
    mask: KindMask,
    /// Explicit worklist stack of pending AST nodes.
    stack: Vec<TsNode<'ast>>,
}

impl<'ast> TokenKindScanner<'ast, '_> {
    /// Scan direct children of `node`, recording lexical tokens/whitespace and queueing AST children.
    fn scan_children(&mut self, node: TsNode<'ast>) {
        let mut cursor = node.walk();
        let mut prev_end = node.start_byte();
        for child in node.children(&mut cursor) {
            let child_start = child.start_byte();
            let child_end = child.end_byte();
            if prev_end < child_start {
                self.mask.extend([self.ws_kind]);
            }
            if self.tables.is_ast(child.kind_id()) == Flag::Lowered {
                self.mask.extend([self.tables.kind_bits(child.kind_id())]);
            } else {
                self.stack.push(child);
            }
            if child_end > prev_end {
                prev_end = child_end;
            }
        }
        if prev_end < node.end_byte() {
            self.mask.extend([self.ws_kind]);
        }
    }
}

/// Compute the exact set of lexical token kinds present anywhere in `tree`.
pub(in super::super) fn collect_token_kinds(tree: &Tree, tables: &ExGrammarTables) -> KindMask {
    let mut scanner = TokenKindScanner {
        tables,
        ws_kind: syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
        mask: KindMask::EMPTY,
        stack: vec![tree.root_node()],
    };
    while let Some(node) = scanner.stack.pop() {
        let kind_id = node.kind_id();
        if scanner.tables.is_ast(kind_id) == Flag::Lowered {
            scanner.mask.extend([scanner.tables.kind_bits(kind_id)]);
            continue;
        }
        if scanner.tables.is_leaf(kind_id) == Flag::Raised {
            if let ExLeafToken::Present(tok_kind) = scanner.tables.leaf_token(kind_id) {
                scanner.mask.extend([tok_kind]);
            }
            continue;
        }
        scanner.scan_children(node);
    }
    scanner.mask
}
