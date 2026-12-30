//! Lazy raw HTML comment extraction from parsed Markdown HTML blocks and inline HTML nodes.

use super::super::constants::{EMPTY_TEXT, HTML_COMMENT_CLOSE, HTML_COMMENT_OPEN};
use super::super::schemas;
use super::super::types::{LocalPos, MdNodeRecord, MdSlice, MdSource, SourcePos};
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Offset};

/// Collect every HTML `<!-- ... -->` comment occurring in `HtmlBlock` or `InlineHtml` nodes.
///
/// Code blocks and inline code spans are never scanned because only parsed HTML nodes are visited.
pub(in super::super) fn collect_comments(
    nodes: &[MdNodeRecord],
    source: MdSource<'_>,
    bom: Offset,
) -> Box<[RawComment]> {
    let bom_shift = schemas::u32_to_usize(u32::from(bom));
    let mut scanner = CommentScanner {
        bom,
        out: Vec::with_capacity(8_usize),
    };
    for rec in nodes {
        if !matches!(rec.kind, Node::HtmlBlock | Node::InlineHtml) {
            continue;
        }
        let start = schemas::u32_to_usize(u32::from(rec.span.start)).saturating_sub(bom_shift);
        let end = schemas::u32_to_usize(u32::from(rec.span.end)).saturating_sub(bom_shift);
        let Some(slice) = source.0.get(start..end) else {
            continue;
        };
        scanner.scan_html_comments(MdSlice(slice), SourcePos(start));
    }
    scanner.out.into_boxed_slice()
}

/// Scan state while locating non-overlapping HTML `<!-- ... -->` comments in one linear pass.
enum CommentScan {
    /// Currently outside any HTML comment.
    Outside,
    /// Inside an open HTML comment starting at `open_pos`.
    Inside {
        /// Byte offset of `<!--` within the slice.
        open_pos: LocalPos,
        /// Byte offset immediately after `<!--`.
        inner_start: LocalPos,
    },
}

/// Stateful HTML comment scanner accumulating `RawComment` spans.
struct CommentScanner {
    /// Leading BOM byte shift.
    bom: Offset,
    /// Collected raw HTML comments in source order.
    out: Vec<RawComment>,
}

impl CommentScanner {
    /// Scan `slice` (starting at `base` in `source`) for all non-overlapping `<!-- ... -->` comments.
    fn scan_html_comments(&mut self, slice: MdSlice<'_>, base: SourcePos) {
        let bytes = slice.0.as_bytes();
        let open = HTML_COMMENT_OPEN.as_bytes();
        let close = HTML_COMMENT_CLOSE.as_bytes();
        let mut state = CommentScan::Outside;
        let mut cursor = 0_usize;
        while cursor < bytes.len() {
            match state {
                CommentScan::Outside => {
                    let end = cursor.saturating_add(open.len());
                    if bytes.get(cursor..end) == Some(open) {
                        state = CommentScan::Inside {
                            open_pos: LocalPos(cursor),
                            inner_start: LocalPos(end),
                        };
                        cursor = end;
                    } else {
                        cursor = cursor.saturating_add(1_usize);
                    }
                }
                CommentScan::Inside {
                    open_pos,
                    inner_start,
                } => {
                    let end = cursor.saturating_add(close.len());
                    if bytes.get(cursor..end) == Some(close) {
                        let inner_end = cursor;
                        let mut inner = EMPTY_TEXT;
                        if let Some(sub) = slice.0.get(inner_start.0..inner_end) {
                            inner = sub;
                        }
                        let lead = inner.len().saturating_sub(inner.trim_start().len());
                        let trail = inner.len().saturating_sub(inner.trim_end().len());
                        let body_start = inner_start.0.saturating_add(lead).min(inner_end);
                        let body_end = inner_end.saturating_sub(trail).max(body_start);
                        let span = ByteSpan {
                            start: schemas::file_offset(
                                self.bom,
                                SourcePos(base.0.saturating_add(open_pos.0)),
                            ),
                            end: schemas::file_offset(
                                self.bom,
                                SourcePos(base.0.saturating_add(end)),
                            ),
                        };
                        let body = ByteSpan {
                            start: schemas::file_offset(
                                self.bom,
                                SourcePos(base.0.saturating_add(body_start)),
                            ),
                            end: schemas::file_offset(
                                self.bom,
                                SourcePos(base.0.saturating_add(body_end)),
                            ),
                        };
                        self.out.push(RawComment { span, body });
                        state = CommentScan::Outside;
                        cursor = end;
                    } else {
                        cursor = cursor.saturating_add(1_usize);
                    }
                }
            }
        }
    }
}
