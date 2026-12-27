//! Lazy byte-order comment collection over a borrowed Rowan green tree.

use super::super::constants::BLOCK_COMMENT_END;
use super::super::schemas::{self, GreenChild};
use super::super::types::GreenView;
use ra_ap_syntax::SyntaxKind;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Offset};

/// Lazily collect every raw comment in byte order across `root`.
pub(in super::super) fn collect_comments(root: GreenView<'_>, bom: Offset) -> Box<[RawComment]> {
    let mut comments = Vec::with_capacity(8_usize);
    let mut stack = vec![schemas::green_children(root)];
    let mut cursor = u32::from(bom);

    while let Some(iter) = stack.last_mut() {
        let Some(child) = iter.next() else {
            drop(stack.pop());
            continue;
        };
        match child {
            GreenChild::Node { green, .. } => {
                stack.push(schemas::green_children(green));
            }
            GreenChild::Token { kind, len, text } => {
                let start = cursor;
                cursor = cursor.saturating_add(u32::from(len));
                if kind == SyntaxKind::COMMENT {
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
