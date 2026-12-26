//! Lazy raw HTML comment extraction from parsed Markdown HTML blocks and inline HTML nodes.

use super::super::constants::{HTML_COMMENT_CLOSE, HTML_COMMENT_OPEN};
use super::super::schemas;
use super::super::types::{MdNodeRecord, MdSource, SourcePos};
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
    let bom_shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let mut out = Vec::new();
    for rec in nodes {
        if !matches!(rec.kind, Node::HtmlBlock | Node::InlineHtml) {
            continue;
        }
        let start = usize::try_from(u32::from(rec.span.start))
            .unwrap_or(0_usize)
            .saturating_sub(bom_shift);
        let end = usize::try_from(u32::from(rec.span.end))
            .unwrap_or(0_usize)
            .saturating_sub(bom_shift);
        let Some(slice) = source.0.get(start..end) else {
            continue;
        };
        scan_html_comments(slice, start, bom, &mut out);
    }
    out.into_boxed_slice()
}

/// Scan `slice` (starting at `base` in `source`) for all non-overlapping `<!-- ... -->` comments.
fn scan_html_comments(slice: &str, base: usize, bom: Offset, out: &mut Vec<RawComment>) {
    let mut cursor = 0_usize;
    while let Some(rest) = slice.get(cursor..) {
        let Some(rel_open) = rest.find(HTML_COMMENT_OPEN) else {
            break;
        };
        let open_pos = cursor.saturating_add(rel_open);
        let inner_start = open_pos.saturating_add(HTML_COMMENT_OPEN.len());
        let Some(after_open) = slice.get(inner_start..) else {
            break;
        };
        let Some(rel_close) = after_open.find(HTML_COMMENT_CLOSE) else {
            break;
        };
        let inner_end = inner_start.saturating_add(rel_close);
        let close_end = inner_end.saturating_add(HTML_COMMENT_CLOSE.len());

        let inner = slice.get(inner_start..inner_end).unwrap_or_default();
        let lead = inner.len().saturating_sub(inner.trim_start().len());
        let trail = inner.len().saturating_sub(inner.trim_end().len());
        let body_start = inner_start.saturating_add(lead).min(inner_end);
        let body_end = inner_end.saturating_sub(trail).max(body_start);

        let span = ByteSpan {
            start: schemas::file_offset(bom, SourcePos(base.saturating_add(open_pos))),
            end: schemas::file_offset(bom, SourcePos(base.saturating_add(close_end))),
        };
        let body = ByteSpan {
            start: schemas::file_offset(bom, SourcePos(base.saturating_add(body_start))),
            end: schemas::file_offset(bom, SourcePos(base.saturating_add(body_end))),
        };
        out.push(RawComment { span, body });
        cursor = close_end;
    }
}
