//! Lazy byte-order comment collection over a borrowed Rowan green tree.

use super::super::constants::BLOCK_COMMENT_END;
use super::super::schemas;
use super::super::types::GreenView;
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Offset};

/// Explicit traversal step while collecting comments in byte order.
enum CommentStep<'ast> {
    /// Descend into a Rowan green node.
    Node(GreenView<'ast>),
    /// Inspect one lexical token slice.
    Token(SyntaxKind, LexemeText<'ast>),
}

/// Lazily collect every raw comment in byte order across `root`.
pub(in super::super) fn collect_comments(root: GreenView<'_>, bom: Offset) -> Box<[RawComment]> {
    let mut comments = Vec::new();
    let mut stack = vec![CommentStep::Node(root)];
    let mut cursor = u32::from(bom);

    while let Some(step) = stack.pop() {
        match step {
            CommentStep::Node(green) => {
                let start = stack.len();
                for child in green.0.children() {
                    match child {
                        NodeOrToken::Node(node) => stack.push(CommentStep::Node(GreenView(node))),
                        NodeOrToken::Token(tok) => {
                            stack.push(CommentStep::Token(
                                schemas::raw_kind(tok.kind().0),
                                LexemeText(tok.text()),
                            ));
                        }
                    }
                }
                if let Some(added) = stack.get_mut(start..) {
                    added.reverse();
                }
            }
            CommentStep::Token(raw_tok, text) => {
                let len = u32::try_from(text.0.len()).unwrap_or(u32::MAX);
                let start = cursor;
                cursor = cursor.saturating_add(len);
                if raw_tok == SyntaxKind::COMMENT {
                    let finish = if text.0.as_bytes().get(1) == Some(&b'*') {
                        if text.0.ends_with(BLOCK_COMMENT_END) {
                            cursor.saturating_sub(2)
                        } else {
                            cursor
                        }
                    } else {
                        cursor.saturating_sub(u32::from(text.0.ends_with('\r')))
                    };
                    comments.push(RawComment {
                        span: ByteSpan {
                            start: Offset::from(start),
                            end: Offset::from(cursor),
                        },
                        body: ByteSpan {
                            start: Offset::from(start.saturating_add(2)),
                            end: Offset::from(finish),
                        },
                    });
                }
            }
        }
    }
    comments.into_boxed_slice()
}
