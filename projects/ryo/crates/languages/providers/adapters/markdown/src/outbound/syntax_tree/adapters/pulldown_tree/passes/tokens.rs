//! Lazy lexical token emission and O(N + T) per-owner bucketing for `pulldown_tree`.

use super::super::constants::EMPTY_TEXT;
use super::super::schemas;
use super::super::types::{
    AtxParts, BlockquoteDepth, DelimLen, LazyMdTokens, LocalPos, MdNode, MdNodeCount, MdNodeRecord,
    MdSource, NodeLink, SourcePos, VerbatimSpan,
};
use super::blank_lines;
use super::token_sink::TokenCollector;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK,
    NodeOperator, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Offset};

/// Whether an ATX heading ends with an explicit closing `#` sequence.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AtxClosing {
    /// Open ATX heading (`# Title`).
    Open,
    /// Closed ATX heading (`# Title #`).
    Closed,
}

/// Parameters for line-by-line lexical token emission over a verbatim block range.
#[derive(Clone, Copy)]
pub(super) struct LineEmitSpec<'a> {
    /// Owning block node handle.
    owner: MdNode,
    /// Borrowed BOM-stripped source.
    source: MdSource<'a>,
    /// Leading BOM byte shift.
    bom: Offset,
    /// Inclusive body start offset in `source`.
    start: SourcePos,
    /// Exclusive body end offset in `source`.
    end: SourcePos,
    /// Token kind to emit for each line.
    kind: Token,
}

/// Parameters for emitting `>` blockquote markers and trailing horizontal spaces on each line.
#[derive(Clone, Copy)]
pub(super) struct BlockquoteEmitSpec<'a> {
    /// Owning `Blockquote` node handle.
    owner: MdNode,
    /// Borrowed BOM-stripped source.
    source: MdSource<'a>,
    /// Leading BOM byte shift.
    bom: Offset,
    /// Inclusive blockquote start offset in `source`.
    start: SourcePos,
    /// Exclusive blockquote end offset in `source`.
    end: SourcePos,
    /// 1-based nesting depth of this blockquote.
    depth: BlockquoteDepth,
}

/// Single-pass state while locating the target `>` marker and its trailing whitespace.
enum BqLineState {
    /// Scanning leading spaces/tabs and earlier `>` markers.
    Seeking {
        /// Number of `>` markers seen so far on this line.
        seen: BlockquoteDepth,
    },
    /// Target marker emitted; accumulating immediately following spaces/tabs.
    TrailingWs {
        /// Start byte offset of trailing horizontal whitespace.
        ws_start: LocalPos,
    },
}

/// Preorder traversal frame carrying the next sibling to visit and enclosing blockquote depth.
struct DepthFrame {
    /// Next sibling node to visit.
    next: NodeLink,
    /// Number of enclosing `Blockquote` ancestors.
    bq_depth: BlockquoteDepth,
}

/// Stateful per-document token emitter owning the underlying `TokenCollector`.
struct TokenEmitter<'a> {
    /// Underlying token sink and observed kind bitset.
    collector: TokenCollector<'a>,
}

impl TokenEmitter<'_> {
    /// Emit all direct tokens belonging to `node` (except `BlankLine`s emitted separately).
    fn emit_node_tokens(
        &mut self,
        node: MdNode,
        record: &MdNodeRecord,
        blockquote_depth: BlockquoteDepth,
    ) {
        let collector = &mut self.collector;
        let bom_shift = schemas::u32_to_usize(u32::from(collector.bom));
        let start = SourcePos(
            schemas::u32_to_usize(u32::from(record.span.start)).saturating_sub(bom_shift),
        );
        let end =
            SourcePos(schemas::u32_to_usize(u32::from(record.span.end)).saturating_sub(bom_shift));
        match record.kind {
            Node::Document => {
                if u32::from(collector.bom) > 0_u32 {
                    collector.push(
                        node,
                        Kind::Extra(Extra::ByteOrderMark),
                        FieldCode::NO_FIELD,
                        ByteSpan {
                            start: Offset::from(0_u32),
                            end: collector.bom,
                        },
                        TokenSignificance::Trivia,
                    );
                }
            }
            Node::Blockquote => emit_blockquote_markers(
                collector,
                BlockquoteEmitSpec {
                    owner: node,
                    source: collector.source,
                    bom: collector.bom,
                    start,
                    end,
                    depth: blockquote_depth,
                },
            ),
            Node::Heading => emit_heading_tokens(collector, node, start, end),
            Node::FencedCodeBlock => emit_fenced_code_tokens(collector, node, start, end),
            Node::IndentedCodeBlock => emit_lines(collector, node, start, end, Token::CodeLine),
            Node::HtmlBlock => emit_lines(collector, node, start, end, Token::HtmlLine),
            Node::FrontMatter => emit_lines(collector, node, start, end, Token::FrontMatterLine),
            Node::Table => emit_table_delimiter_token(collector, node, start, end),
            Node::TableHead | Node::TableRow => {
                collector.push_span(node, Token::TableRowSpan, record.span);
            }
            Node::ListItem => emit_list_item_tokens(collector, node, start, end),
            Node::Emphasis => {
                emit_delimited_tokens(
                    collector,
                    node,
                    Token::EmphasisDelim,
                    DelimLen(1_usize),
                    start,
                    end,
                );
            }
            Node::Strong => {
                emit_delimited_tokens(
                    collector,
                    node,
                    Token::StrongDelim,
                    DelimLen(2_usize),
                    start,
                    end,
                );
            }
            Node::Link | Node::Image => {
                emit_link_tokens(collector, node, record.operator, start, end)
            }
            Node::Text => collector.push_span(node, Token::TextSpan, record.span),
            Node::InlineCode => collector.push_span(node, Token::InlineCodeSpan, record.span),
            Node::InlineHtml => collector.push_span(node, Token::InlineHtmlSpan, record.span),
            Node::ThematicBreak => collector.push_span(node, Token::ThematicBreakSpan, record.span),
            Node::Paragraph
            | Node::List
            | Node::TableCell
            | Node::LinkDefinition
            | Node::FootnoteDefinition
            | Node::Strikethrough
            | Node::SoftBreak
            | Node::HardBreak
            | Node::FootnoteReference
            | Node::TaskMarker => {}
        }
    }
}

/// Emit one line token per line in `[start, end)` for `owner`.
#[inline]
pub(super) fn emit_lines(
    collector: &mut TokenCollector<'_>,
    owner: MdNode,
    start: SourcePos,
    end: SourcePos,
    kind: Token,
) {
    emit_lines_as(
        collector,
        LineEmitSpec {
            owner,
            source: collector.source,
            bom: collector.bom,
            start,
            end,
            kind,
        },
    );
}

/// Emit delimiter and trivia tokens for one ATX or Setext heading.
pub(super) fn emit_heading_tokens(
    collector: &mut TokenCollector<'_>,
    node: MdNode,
    start: SourcePos,
    trim_end: SourcePos,
) {
    let mut raw = EMPTY_TEXT;
    if let Some(slice) = collector.source.0.get(start.0..trim_end.0) {
        raw = slice;
    }
    if raw.trim_start_matches(' ').starts_with('#') {
        let parts = schemas::split_atx_heading(collector.source, start.0, trim_end.0);
        let closing = if parts.close_end.0 > parts.close_start.0 {
            AtxClosing::Closed
        } else {
            AtxClosing::Open
        };
        emit_atx_heading_tokens(collector, node, &parts, closing);
    } else {
        let (u_start, u_end) =
            schemas::find_setext_underline(collector.source, start.0, trim_end.0);
        collector.push(
            node,
            Kind::Token(Token::SetextUnderline),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, u_start, u_end),
            TokenSignificance::Significant,
        );
    }
}

/// Emit delimiter and horizontal-whitespace tokens for one ATX heading.
pub(super) fn emit_atx_heading_tokens(
    collector: &mut TokenCollector<'_>,
    node: MdNode,
    parts: &AtxParts,
    closing: AtxClosing,
) {
    collector.push(
        node,
        Kind::Token(Token::AtxOpen),
        FieldCode::NO_FIELD,
        schemas::file_span(collector.bom, parts.open_start, parts.open_end),
        TokenSignificance::Significant,
    );
    if parts.content_start.0 > parts.open_end.0 {
        collector.push(
            node,
            Kind::Extra(Extra::Whitespace),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, parts.open_end, parts.content_start),
            TokenSignificance::Trivia,
        );
    }
    if closing == AtxClosing::Closed {
        if parts.close_start.0 > parts.content_end.0 {
            collector.push(
                node,
                Kind::Extra(Extra::Whitespace),
                FieldCode::NO_FIELD,
                schemas::file_span(collector.bom, parts.content_end, parts.close_start),
                TokenSignificance::Trivia,
            );
        }
        collector.push(
            node,
            Kind::Token(Token::AtxClose),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, parts.close_start, parts.close_end),
            TokenSignificance::Significant,
        );
    }
}

/// Emit opening fence, info string, closing fence, and body line tokens for a fenced code block.
pub(super) fn emit_fenced_code_tokens(
    collector: &mut TokenCollector<'_>,
    node: MdNode,
    start: SourcePos,
    trim_end: SourcePos,
) {
    let parts = schemas::split_fence_open(collector.source, start.0, trim_end.0);
    collector.push(
        node,
        Kind::Token(Token::CodeFence),
        FieldCode::NO_FIELD,
        schemas::file_span(collector.bom, parts.fence_start, parts.fence_end),
        TokenSignificance::Significant,
    );
    if parts.info_end.0 > parts.info_start.0 {
        collector.push(
            node,
            Kind::Token(Token::InfoString),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, parts.info_start, parts.info_end),
            TokenSignificance::Significant,
        );
    }
    let body_end = emit_closing_fence_if_present(collector, node, parts.after_open_line, trim_end);
    emit_lines_as(
        collector,
        LineEmitSpec {
            owner: node,
            source: collector.source,
            bom: collector.bom,
            start: parts.after_open_line,
            end: body_end,
            kind: Token::CodeLine,
        },
    );
}

/// Check if the last line of a fenced code block is a closing fence; emit `CodeFence` and return body end.
pub(super) fn emit_closing_fence_if_present(
    collector: &mut TokenCollector<'_>,
    owner: MdNode,
    body_start: SourcePos,
    trim_end: SourcePos,
) -> SourcePos {
    if trim_end.0 <= body_start.0 {
        return trim_end;
    }
    let bytes = collector.source.0.as_bytes();
    let mut line_start = trim_end.0;
    while line_start > body_start.0 && bytes.get(line_start.saturating_sub(1_usize)) != Some(&b'\n')
    {
        line_start -= 1_usize;
    }
    let Some(line) = collector.source.0.get(line_start..trim_end.0) else {
        return trim_end;
    };
    let trimmed = line.trim();
    let trimmed_bytes = trimmed.as_bytes();
    let Some((&fence, rest)) = trimmed_bytes.split_first() else {
        return trim_end;
    };
    if trimmed_bytes.len() < 3_usize || !matches!(fence, b'`' | b'~') {
        return trim_end;
    }
    for &byte in rest {
        if byte != fence {
            return trim_end;
        }
    }
    let lead = line.len().saturating_sub(line.trim_start().len());
    let f_start = line_start.saturating_add(lead);
    let f_end = f_start.saturating_add(trimmed.len());
    collector.push(
        owner,
        Kind::Token(Token::CodeFence),
        FieldCode::NO_FIELD,
        schemas::file_span(collector.bom, SourcePos(f_start), SourcePos(f_end)),
        TokenSignificance::Significant,
    );
    SourcePos(line_start)
}

/// Emit bullet/ordered list marker and following horizontal whitespace for one `ListItem`.
pub(super) fn emit_list_item_tokens(
    collector: &mut TokenCollector<'_>,
    node: MdNode,
    start: SourcePos,
    trim_end: SourcePos,
) {
    let bytes = collector.source.0.as_bytes();
    let mut line_end = start.0.min(trim_end.0);
    while line_end < trim_end.0 && bytes.get(line_end) != Some(&b'\n') {
        line_end += 1_usize;
    }
    if line_end > start.0 && bytes.get(line_end.saturating_sub(1_usize)) == Some(&b'\r') {
        line_end -= 1_usize;
    }
    let mut pos = start.0.min(line_end);
    while pos < line_end && matches!(bytes.get(pos), Some(b' ' | b'\t')) {
        pos += 1_usize;
    }
    let marker_start = pos;
    let is_ordered = bytes.get(pos).is_some_and(u8::is_ascii_digit);
    let (marker_end, marker_kind) = if is_ordered {
        while pos < line_end && bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1_usize;
        }
        if pos < line_end && matches!(bytes.get(pos), Some(b'.' | b')')) {
            pos += 1_usize;
        }
        (pos, Token::OrderedMarker)
    } else if pos < line_end && matches!(bytes.get(pos), Some(b'-' | b'*' | b'+')) {
        pos += 1_usize;
        (pos, Token::BulletMarker)
    } else {
        (pos, Token::BulletMarker)
    };
    if marker_end > marker_start {
        collector.push(
            node,
            Kind::Token(marker_kind),
            FieldCode::NO_FIELD,
            schemas::file_span(
                collector.bom,
                SourcePos(marker_start),
                SourcePos(marker_end),
            ),
            TokenSignificance::Significant,
        );
        let ws_start = marker_end;
        let mut ws_end = ws_start;
        while ws_end < line_end && matches!(bytes.get(ws_end), Some(b' ' | b'\t')) {
            ws_end += 1_usize;
        }
        if ws_end > ws_start {
            collector.push(
                node,
                Kind::Extra(Extra::Whitespace),
                FieldCode::NO_FIELD,
                schemas::file_span(collector.bom, SourcePos(ws_start), SourcePos(ws_end)),
                TokenSignificance::Trivia,
            );
        }
    }
}

/// Emit opening and closing inline delimiter tokens for `Emphasis` or `Strong`.
pub(super) fn emit_delimited_tokens(
    collector: &mut TokenCollector<'_>,
    node: MdNode,
    delim_kind: Token,
    delim_len: DelimLen,
    start: SourcePos,
    end: SourcePos,
) {
    let open_end = start.0.saturating_add(delim_len.0).min(end.0);
    if open_end > start.0 {
        collector.push(
            node,
            Kind::Token(delim_kind),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, start, SourcePos(open_end)),
            TokenSignificance::Significant,
        );
        let close_start = end.0.saturating_sub(delim_len.0).max(open_end);
        if end.0 > close_start {
            collector.push(
                node,
                Kind::Token(delim_kind),
                FieldCode::NO_FIELD,
                schemas::file_span(collector.bom, SourcePos(close_start), end),
                TokenSignificance::Significant,
            );
        }
    }
}

/// Emit raw `LinkLabel` (`[...]`) or `LinkDest` (autolink) token for a `Link` or `Image`.
pub(super) fn emit_link_tokens(
    collector: &mut TokenCollector<'_>,
    owner: MdNode,
    operator: NodeOperator,
    start: SourcePos,
    end: SourcePos,
) {
    let is_autolink = matches!(
        operator,
        NodeOperator::Present { kind, .. }
            if kind == schemas::token_bits(Token::Autolink)
                || kind == schemas::token_bits(Token::EmailAutolink)
    );
    if is_autolink {
        collector.push(
            owner,
            Kind::Token(Token::LinkDest),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, start, end),
            TokenSignificance::Significant,
        );
        return;
    }
    let Some(raw) = collector.source.0.get(start.0..end.0) else {
        return;
    };
    let bytes = raw.as_bytes();
    let mut rel_open = bytes.len();
    let mut depth = 0_usize;
    let mut close_rel = 0_usize;
    let mut cursor = 0_usize;
    while let Some(&byte) = bytes.get(cursor) {
        if depth == 0_usize {
            if byte == b'[' {
                rel_open = cursor;
                depth = 1_usize;
            }
        } else {
            match byte {
                b'\\' => cursor = cursor.saturating_add(1_usize),
                b'[' => depth = depth.saturating_add(1_usize),
                b']' => {
                    depth = depth.saturating_sub(1_usize);
                    if depth == 0_usize {
                        close_rel = cursor;
                        break;
                    }
                }
                _ => {}
            }
        }
        cursor = cursor.saturating_add(1_usize);
    }
    if rel_open < bytes.len() && close_rel > rel_open {
        let lbl_start = start.0.saturating_add(rel_open);
        let lbl_end = start.0.saturating_add(close_rel).saturating_add(1_usize);
        collector.push(
            owner,
            Kind::Token(Token::LinkLabel),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, SourcePos(lbl_start), SourcePos(lbl_end)),
            TokenSignificance::Significant,
        );
    }
}

/// Emit `TableDelimiterRow` token on `Table` (the second line of the table).
pub(super) fn emit_table_delimiter_token(
    collector: &mut TokenCollector<'_>,
    owner: MdNode,
    start: SourcePos,
    end: SourcePos,
) {
    let bytes = collector.source.0.as_bytes();
    let clamped_end = end.0.min(bytes.len());
    let mut pos = start.0.min(clamped_end);
    while pos < clamped_end && bytes.get(pos) != Some(&b'\n') {
        pos += 1_usize;
    }
    if pos >= clamped_end {
        return;
    }
    pos += 1_usize;
    let delim_start = pos;
    while pos < clamped_end && bytes.get(pos) != Some(&b'\n') {
        pos += 1_usize;
    }
    let delim_end = if pos > delim_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r') {
        pos.saturating_sub(1_usize)
    } else {
        pos
    };
    if delim_end > delim_start {
        collector.push(
            owner,
            Kind::Token(Token::TableDelimiterRow),
            FieldCode::NO_FIELD,
            schemas::file_span(collector.bom, SourcePos(delim_start), SourcePos(delim_end)),
            TokenSignificance::Significant,
        );
    }
}

/// Emit one token per line inside `[spec.start, spec.end)`.
pub(super) fn emit_lines_as(collector: &mut TokenCollector<'_>, spec: LineEmitSpec<'_>) {
    let bytes = spec.source.0.as_bytes();
    let end = spec.end.0.min(bytes.len());
    let start = spec.start.0.min(end);
    let Some(slice) = bytes.get(start..end) else {
        return;
    };
    let mut line_start = start;
    for (offset, &byte) in slice.iter().enumerate() {
        if byte != b'\n' {
            continue;
        }
        let pos = start.saturating_add(offset);
        let line_end = if pos > line_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r')
        {
            pos.saturating_sub(1_usize)
        } else {
            pos
        };
        collector.push(
            spec.owner,
            Kind::Token(spec.kind),
            FieldCode::NO_FIELD,
            schemas::file_span(spec.bom, SourcePos(line_start), SourcePos(line_end)),
            TokenSignificance::Significant,
        );
        line_start = pos.saturating_add(1_usize);
    }
    if line_start < end {
        let line_end = if end > line_start && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r')
        {
            end.saturating_sub(1_usize)
        } else {
            end
        };
        collector.push(
            spec.owner,
            Kind::Token(spec.kind),
            FieldCode::NO_FIELD,
            schemas::file_span(spec.bom, SourcePos(line_start), SourcePos(line_end)),
            TokenSignificance::Significant,
        );
    }
}

/// Emit `BlockquoteMarker` (`>`) and immediately following `Extra::Whitespace` tokens on each line.
pub(super) fn emit_blockquote_markers(
    collector: &mut TokenCollector<'_>,
    spec: BlockquoteEmitSpec<'_>,
) {
    let bytes = spec.source.0.as_bytes();
    let end = spec.end.0.min(bytes.len());
    let start = spec.start.0.min(end);
    let Some(slice) = bytes.get(start..end) else {
        return;
    };
    let mut line_start = start;
    for (offset, &byte) in slice.iter().enumerate() {
        if byte != b'\n' {
            continue;
        }
        let pos = start.saturating_add(offset);
        let line_end = if pos > line_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r')
        {
            pos.saturating_sub(1_usize)
        } else {
            pos
        };
        emit_blockquote_line_marker(collector, spec, SourcePos(line_start), SourcePos(line_end));
        line_start = pos.saturating_add(1_usize);
    }
    if line_start < end {
        let line_end = if end > line_start && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r')
        {
            end.saturating_sub(1_usize)
        } else {
            end
        };
        emit_blockquote_line_marker(collector, spec, SourcePos(line_start), SourcePos(line_end));
    }
}

/// Locate and emit the `spec.depth`-th `>` marker on `[line_start, line_end)`.
pub(super) fn emit_blockquote_line_marker(
    collector: &mut TokenCollector<'_>,
    spec: BlockquoteEmitSpec<'_>,
    line_start: SourcePos,
    line_end: SourcePos,
) {
    let bytes = spec.source.0.as_bytes();
    let mut cursor = line_start.0;
    let mut state = BqLineState::Seeking {
        seen: BlockquoteDepth(0_usize),
    };
    while cursor < line_end.0 {
        let Some(&byte) = bytes.get(cursor) else {
            break;
        };
        match state {
            BqLineState::Seeking { seen } => {
                if matches!(byte, b' ' | b'\t') {
                    cursor = cursor.saturating_add(1_usize);
                } else if byte == b'>' {
                    let next_seen = BlockquoteDepth(seen.0.saturating_add(1_usize));
                    let marker_pos = cursor;
                    cursor = cursor.saturating_add(1_usize);
                    if next_seen == spec.depth {
                        collector.push(
                            spec.owner,
                            Kind::Token(Token::BlockquoteMarker),
                            FieldCode::NO_FIELD,
                            schemas::file_span(spec.bom, SourcePos(marker_pos), SourcePos(cursor)),
                            TokenSignificance::Significant,
                        );
                        state = BqLineState::TrailingWs {
                            ws_start: LocalPos(cursor),
                        };
                    } else {
                        state = BqLineState::Seeking { seen: next_seen };
                    }
                } else {
                    break;
                }
            }
            BqLineState::TrailingWs { ws_start } => {
                if matches!(byte, b' ' | b'\t') {
                    cursor = cursor.saturating_add(1_usize);
                } else {
                    if cursor > ws_start.0 {
                        collector.push(
                            spec.owner,
                            Kind::Extra(Extra::Whitespace),
                            FieldCode::NO_FIELD,
                            schemas::file_span(spec.bom, SourcePos(ws_start.0), SourcePos(cursor)),
                            TokenSignificance::Trivia,
                        );
                    }
                    return;
                }
            }
        }
    }
    if let BqLineState::TrailingWs { ws_start } = state
        && cursor > ws_start.0
    {
        collector.push(
            spec.owner,
            Kind::Extra(Extra::Whitespace),
            FieldCode::NO_FIELD,
            schemas::file_span(spec.bom, SourcePos(ws_start.0), SourcePos(cursor)),
            TokenSignificance::Trivia,
        );
    }
}

/// Lazily materialize all per-node direct lexical tokens and `KindMask` in O(N + T).
pub(in super::super) fn collect_tokens(
    nodes: &[MdNodeRecord],
    verbatim_spans: &[VerbatimSpan],
    source: MdSource<'_>,
    bom: Offset,
) -> LazyMdTokens {
    let mut emitter = TokenEmitter {
        collector: TokenCollector {
            raw_tokens: Vec::new(),
            token_kinds: EMPTY_KIND_MASK,
            source,
            bom,
        },
    };

    if let Some(root_rec) = nodes.first() {
        emitter.emit_node_tokens(MdNode(0_u32), root_rec, BlockquoteDepth(0_usize));
        let mut stack = Vec::with_capacity(16_usize);
        stack.push(DepthFrame {
            next: root_rec.first_child,
            bq_depth: BlockquoteDepth(0_usize),
        });
        while let Some(top) = stack.last_mut() {
            let current = match top.next {
                NodeLink::None => {
                    stack.truncate(stack.len().saturating_sub(1_usize));
                    continue;
                }
                NodeLink::Node(node) => node,
            };
            let Some(rec) = nodes.get(schemas::u32_to_usize(current.0)) else {
                top.next = NodeLink::None;
                continue;
            };
            top.next = rec.next_sibling;
            let child_depth = if rec.kind == Node::Blockquote {
                BlockquoteDepth(top.bq_depth.0.saturating_add(1_usize))
            } else {
                top.bq_depth
            };
            emitter.emit_node_tokens(current, rec, child_depth);
            if rec.first_child != NodeLink::None {
                stack.push(DepthFrame {
                    next: rec.first_child,
                    bq_depth: child_depth,
                });
            }
        }
    }

    let mut collector = emitter.collector;
    let blank_line_steps = blank_lines::emit_blank_lines(&mut collector, nodes, verbatim_spans);
    let bucketed = blank_lines::bucket_tokens(MdNodeCount(nodes.len()), collector.raw_tokens);
    debug_assert!(
        blank_line_steps.0 <= nodes.len().saturating_mul(2_usize).saturating_add(16_usize),
        "blank-line ownership walk must remain linear"
    );
    LazyMdTokens {
        tokens: bucketed.tokens,
        ranges: bucketed.ranges,
        token_kinds: collector.token_kinds,
        #[cfg(test)]
        blank_line_steps,
    }
}
