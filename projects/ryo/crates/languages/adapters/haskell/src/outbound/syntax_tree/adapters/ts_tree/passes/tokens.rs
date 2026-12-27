//! Direct lexical token and whitespace-trivia projection for `tree-sitter-haskell` nodes.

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

/// Cohesive token emitter appending selected tokens and whitespace trivia into a caller buffer.
struct TokenEmitter<'a> {
    /// Vocabulary kind for Haskell whitespace trivia.
    ws_kind: KindBits,
    /// Active token filter.
    selection: TokenSelection,
    /// Destination token buffer.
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
    if schemas::is_leaf(tables, raw.kind_id()) == Flag::Raised {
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

/// Explicit-stack collector accumulating the exact `KindMask` of lexical tokens in a tree.
struct TokenKindCollector<'ast, 't> {
    /// Precomputed grammar tables.
    tables: &'t GrammarTables,
    /// Vocabulary kind for Haskell whitespace trivia.
    ws_kind: KindBits,
    /// Accumulated lexical token kind mask.
    mask: KindMask,
    /// Explicit worklist of AST nodes to inspect.
    stack: Vec<TsNode<'ast>>,
}

impl<'ast> TokenKindCollector<'ast, '_> {
    /// Scan direct children of `node`, recording tokens/whitespace and pushing AST children.
    fn scan_children(&mut self, node: TsNode<'ast>) {
        let mut cursor = node.walk();
        let mut prev_end = node.start_byte();
        if cursor.goto_first_child() {
            for _ in 0_usize..node.child_count() {
                let child = cursor.node();
                let child_start = child.start_byte();
                let child_end = child.end_byte();
                if prev_end < child_start {
                    self.mask.extend([self.ws_kind]);
                }
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Lowered {
                    self.mask
                        .extend([schemas::kind_bits(self.tables, child.kind_id())]);
                } else {
                    self.stack.push(child);
                }
                if child_end > prev_end {
                    prev_end = child_end;
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if prev_end < node.end_byte() {
            self.mask.extend([self.ws_kind]);
        }
    }
}

/// Compute the exact set of lexical token kinds present anywhere in `tree`.
pub(in super::super) fn collect_token_kinds(tree: &Tree, tables: &GrammarTables) -> KindMask {
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let mut collector = TokenKindCollector {
        tables,
        ws_kind,
        mask: KindMask::EMPTY,
        stack: Vec::with_capacity(64_usize),
    };
    collector.stack.push(tree.root_node());
    while let Some(node) = collector.stack.pop() {
        let kind_id = node.kind_id();
        if schemas::is_ast(tables, kind_id) == Flag::Lowered {
            collector.mask.extend([schemas::kind_bits(tables, kind_id)]);
            continue;
        }
        if schemas::is_leaf(tables, kind_id) == Flag::Raised {
            if let LeafToken::Present(tok_kind) = schemas::leaf_token(tables, kind_id) {
                collector.mask.extend([tok_kind]);
            }
            continue;
        }
        collector.scan_children(node);
    }
    collector.mask
}
