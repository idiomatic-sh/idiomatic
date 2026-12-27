//! Lazy lexical token emission and O(N + T) per-owner bucketing for `pulldown_tree`.

mod blank_lines;

use super::super::schemas;
use super::super::types::{
    AtxParts, LazyMdTokens, MdNode, MdNodeRecord, MdSource, NodeLink, OwnedToken, SourcePos,
    VerbatimSpan,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeOperator, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Offset};

/// Whether an ATX heading ends with an explicit closing `#` sequence.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AtxClosing {
    /// Open ATX heading (`# Title`).
    Open,
    /// Closed ATX heading (`# Title #`).
    Closed,
}

/// Parameters for line-by-line lexical token emission over a verbatim block range.
#[derive(Clone, Copy)]
struct LineEmitSpec<'a> {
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
struct BlockquoteEmitSpec<'a> {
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
    depth: usize,
}

/// Scratch accumulator for one lazy Markdown token extraction pass.
pub(super) struct TokenCollector<'a> {
    /// Unsorted direct tokens tagged with their owning `MdNode`.
    pub(super) raw_tokens: Vec<OwnedToken>,
    /// Exact bitset of observed lexical token kinds across the document.
    pub(super) token_kinds: KindMask,
    /// Borrowed UTF-8 Markdown source text after any leading BOM.
    pub(super) source: MdSource<'a>,
    /// Leading BOM byte shift.
    pub(super) bom: Offset,
}

impl TokenCollector<'_> {
    /// Append one lexical token for `owner` and record its kind in `token_kinds`.
    #[inline]
    pub(super) fn push(
        &mut self,
        owner: MdNode,
        kind: Kind,
        field: FieldCode,
        span: ByteSpan,
        significance: TokenSignificance,
    ) {
        let bits = syntax_types::kind_bits(kind);
        self.token_kinds.extend([bits]);
        self.raw_tokens.push(OwnedToken {
            owner,
            token: SyntaxToken {
                kind: bits,
                field,
                span,
                significance,
            },
        });
    }

    /// Push a single significant token covering `span` with no field role.
    #[inline]
    fn push_span(&mut self, node: MdNode, token: Token, span: ByteSpan) {
        self.push(
            node,
            Kind::Token(token),
            FieldCode::NO_FIELD,
            span,
            TokenSignificance::Significant,
        );
    }

    /// Emit all direct tokens belonging to `node` (except `BlankLine`s emitted separately).
    fn emit_node_tokens(&mut self, node: MdNode, record: &MdNodeRecord, blockquote_depth: usize) {
        let bom_shift = usize::try_from(u32::from(self.bom)).unwrap_or(0_usize);
        let start = SourcePos(
            usize::try_from(u32::from(record.span.start))
                .unwrap_or(0_usize)
                .saturating_sub(bom_shift),
        );
        let end = SourcePos(
            usize::try_from(u32::from(record.span.end))
                .unwrap_or(0_usize)
                .saturating_sub(bom_shift),
        );
        match record.kind {
            Node::Document => {
                if u32::from(self.bom) > 0_u32 {
                    self.push(
                        node,
                        Kind::Extra(Extra::ByteOrderMark),
                        FieldCode::NO_FIELD,
                        ByteSpan {
                            start: Offset::from(0_u32),
                            end: self.bom,
                        },
                        TokenSignificance::Trivia,
                    );
                }
            }
            Node::Blockquote => self.emit_blockquote_markers(BlockquoteEmitSpec {
                owner: node,
                source: self.source,
                bom: self.bom,
                start,
                end,
                depth: blockquote_depth,
            }),
            Node::Heading => self.emit_heading_tokens(node, start, end),
            Node::FencedCodeBlock => self.emit_fenced_code_tokens(node, start, end),
            Node::IndentedCodeBlock => self.emit_lines(node, start, end, Token::CodeLine),
            Node::HtmlBlock => self.emit_lines(node, start, end, Token::HtmlLine),
            Node::FrontMatter => self.emit_lines(node, start, end, Token::FrontMatterLine),
            Node::Table => self.emit_table_delimiter_token(node, start, end),
            Node::TableHead | Node::TableRow => {
                self.push_span(node, Token::TableRowSpan, record.span);
            }
            Node::ListItem => self.emit_list_item_tokens(node, start, end),
            Node::Emphasis => {
                self.emit_delimited_tokens(node, Token::EmphasisDelim, 1_usize, start, end);
            }
            Node::Strong => {
                self.emit_delimited_tokens(node, Token::StrongDelim, 2_usize, start, end);
            }
            Node::Link | Node::Image => self.emit_link_tokens(node, record.operator, start, end),
            Node::Text => self.push_span(node, Token::TextSpan, record.span),
            Node::InlineCode => self.push_span(node, Token::InlineCodeSpan, record.span),
            Node::InlineHtml => self.push_span(node, Token::InlineHtmlSpan, record.span),
            Node::ThematicBreak => self.push_span(node, Token::ThematicBreakSpan, record.span),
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

    /// Emit one line token per line in `[start, end)` for `owner`.
    #[inline]
    fn emit_lines(&mut self, owner: MdNode, start: SourcePos, end: SourcePos, kind: Token) {
        self.emit_lines_as(LineEmitSpec {
            owner,
            source: self.source,
            bom: self.bom,
            start,
            end,
            kind,
        });
    }

    /// Emit delimiter and trivia tokens for one ATX or Setext heading.
    fn emit_heading_tokens(&mut self, node: MdNode, start: SourcePos, trim_end: SourcePos) {
        let mut raw = "";
        if let Some(slice) = self.source.0.get(start.0..trim_end.0) {
            raw = slice;
        }
        if raw.trim_start_matches(' ').starts_with('#') {
            let parts = schemas::split_atx_heading(self.source, start.0, trim_end.0);
            let closing = if parts.close_end.0 > parts.close_start.0 {
                AtxClosing::Closed
            } else {
                AtxClosing::Open
            };
            self.emit_atx_heading_tokens(node, &parts, closing);
        } else {
            let (u_start, u_end) = schemas::find_setext_underline(self.source, start.0, trim_end.0);
            self.push(
                node,
                Kind::Token(Token::SetextUnderline),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, u_start, u_end),
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit delimiter and horizontal-whitespace tokens for one ATX heading.
    fn emit_atx_heading_tokens(&mut self, node: MdNode, parts: &AtxParts, closing: AtxClosing) {
        self.push(
            node,
            Kind::Token(Token::AtxOpen),
            FieldCode::NO_FIELD,
            schemas::file_span(self.bom, parts.open_start, parts.open_end),
            TokenSignificance::Significant,
        );
        if parts.content_start.0 > parts.open_end.0 {
            self.push(
                node,
                Kind::Extra(Extra::Whitespace),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, parts.open_end, parts.content_start),
                TokenSignificance::Trivia,
            );
        }
        if closing == AtxClosing::Closed {
            if parts.close_start.0 > parts.content_end.0 {
                self.push(
                    node,
                    Kind::Extra(Extra::Whitespace),
                    FieldCode::NO_FIELD,
                    schemas::file_span(self.bom, parts.content_end, parts.close_start),
                    TokenSignificance::Trivia,
                );
            }
            self.push(
                node,
                Kind::Token(Token::AtxClose),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, parts.close_start, parts.close_end),
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit opening fence, info string, closing fence, and body line tokens for a fenced code block.
    fn emit_fenced_code_tokens(&mut self, node: MdNode, start: SourcePos, trim_end: SourcePos) {
        let parts = schemas::split_fence_open(self.source, start.0, trim_end.0);
        self.push(
            node,
            Kind::Token(Token::CodeFence),
            FieldCode::NO_FIELD,
            schemas::file_span(self.bom, parts.fence_start, parts.fence_end),
            TokenSignificance::Significant,
        );
        if parts.info_end.0 > parts.info_start.0 {
            self.push(
                node,
                Kind::Token(Token::InfoString),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, parts.info_start, parts.info_end),
                TokenSignificance::Significant,
            );
        }
        let body_end =
            self.emit_closing_fence_if_present(node, parts.after_open_line.0, trim_end.0);
        self.emit_lines_as(LineEmitSpec {
            owner: node,
            source: self.source,
            bom: self.bom,
            start: parts.after_open_line,
            end: SourcePos(body_end),
            kind: Token::CodeLine,
        });
    }

    /// Check if the last line of a fenced code block is a closing fence; emit `CodeFence` and return body end.
    fn emit_closing_fence_if_present(
        &mut self,
        owner: MdNode,
        body_start: usize,
        trim_end: usize,
    ) -> usize {
        if trim_end <= body_start {
            return trim_end;
        }
        let bytes = self.source.0.as_bytes();
        let mut line_start = trim_end;
        while line_start > body_start
            && bytes.get(line_start.saturating_sub(1_usize)) != Some(&b'\n')
        {
            line_start -= 1_usize;
        }
        let Some(line) = self.source.0.get(line_start..trim_end) else {
            return trim_end;
        };
        let trimmed = line.trim();
        let is_close = trimmed.len() >= 3_usize
            && (trimmed.bytes().all(|byte| byte == b'`')
                || trimmed.bytes().all(|byte| byte == b'~'));
        if is_close {
            let lead = line.len().saturating_sub(line.trim_start().len());
            let f_start = line_start.saturating_add(lead);
            let f_end = f_start.saturating_add(trimmed.len());
            self.push(
                owner,
                Kind::Token(Token::CodeFence),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, SourcePos(f_start), SourcePos(f_end)),
                TokenSignificance::Significant,
            );
            line_start
        } else {
            trim_end
        }
    }

    /// Emit bullet/ordered list marker and following horizontal whitespace for one `ListItem`.
    fn emit_list_item_tokens(&mut self, node: MdNode, start: SourcePos, trim_end: SourcePos) {
        let bytes = self.source.0.as_bytes();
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
            self.push(
                node,
                Kind::Token(marker_kind),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, SourcePos(marker_start), SourcePos(marker_end)),
                TokenSignificance::Significant,
            );
            let ws_start = marker_end;
            let mut ws_end = ws_start;
            while ws_end < line_end && matches!(bytes.get(ws_end), Some(b' ' | b'\t')) {
                ws_end += 1_usize;
            }
            if ws_end > ws_start {
                self.push(
                    node,
                    Kind::Extra(Extra::Whitespace),
                    FieldCode::NO_FIELD,
                    schemas::file_span(self.bom, SourcePos(ws_start), SourcePos(ws_end)),
                    TokenSignificance::Trivia,
                );
            }
        }
    }

    /// Emit opening and closing inline delimiter tokens for `Emphasis` or `Strong`.
    fn emit_delimited_tokens(
        &mut self,
        node: MdNode,
        delim_kind: Token,
        delim_len: usize,
        start: SourcePos,
        end: SourcePos,
    ) {
        let open_end = start.0.saturating_add(delim_len).min(end.0);
        if open_end > start.0 {
            self.push(
                node,
                Kind::Token(delim_kind),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, start, SourcePos(open_end)),
                TokenSignificance::Significant,
            );
            let close_start = end.0.saturating_sub(delim_len).max(open_end);
            if end.0 > close_start {
                self.push(
                    node,
                    Kind::Token(delim_kind),
                    FieldCode::NO_FIELD,
                    schemas::file_span(self.bom, SourcePos(close_start), end),
                    TokenSignificance::Significant,
                );
            }
        }
    }

    /// Emit raw `LinkLabel` (`[...]`) or `LinkDest` (autolink) token for a `Link` or `Image`.
    fn emit_link_tokens(
        &mut self,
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
            self.push(
                owner,
                Kind::Token(Token::LinkDest),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, start, end),
                TokenSignificance::Significant,
            );
            return;
        }
        let Some(raw) = self.source.0.get(start.0..end.0) else {
            return;
        };
        if let Some(rel_open) = raw.find('[') {
            let bytes = raw.as_bytes();
            let mut depth = 0_usize;
            let mut cursor = rel_open;
            let mut close_rel = 0_usize;
            while let Some(&byte) = bytes.get(cursor) {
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
                cursor = cursor.saturating_add(1_usize);
            }
            if close_rel > rel_open {
                let lbl_start = start.0.saturating_add(rel_open);
                let lbl_end = start.0.saturating_add(close_rel).saturating_add(1_usize);
                self.push(
                    owner,
                    Kind::Token(Token::LinkLabel),
                    FieldCode::NO_FIELD,
                    schemas::file_span(self.bom, SourcePos(lbl_start), SourcePos(lbl_end)),
                    TokenSignificance::Significant,
                );
            }
        }
    }

    /// Emit `TableDelimiterRow` token on `Table` (the second line of the table).
    fn emit_table_delimiter_token(&mut self, owner: MdNode, start: SourcePos, end: SourcePos) {
        let bytes = self.source.0.as_bytes();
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
        let delim_end =
            if pos > delim_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r') {
                pos.saturating_sub(1_usize)
            } else {
                pos
            };
        if delim_end > delim_start {
            self.push(
                owner,
                Kind::Token(Token::TableDelimiterRow),
                FieldCode::NO_FIELD,
                schemas::file_span(self.bom, SourcePos(delim_start), SourcePos(delim_end)),
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit one token per line inside `[spec.start, spec.end)`.
    fn emit_lines_as(&mut self, spec: LineEmitSpec<'_>) {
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
            let line_end =
                if pos > line_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r') {
                    pos.saturating_sub(1_usize)
                } else {
                    pos
                };
            self.push(
                spec.owner,
                Kind::Token(spec.kind),
                FieldCode::NO_FIELD,
                schemas::file_span(spec.bom, SourcePos(line_start), SourcePos(line_end)),
                TokenSignificance::Significant,
            );
            line_start = pos.saturating_add(1_usize);
        }
        if line_start < end {
            let line_end =
                if end > line_start && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r') {
                    end.saturating_sub(1_usize)
                } else {
                    end
                };
            self.push(
                spec.owner,
                Kind::Token(spec.kind),
                FieldCode::NO_FIELD,
                schemas::file_span(spec.bom, SourcePos(line_start), SourcePos(line_end)),
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit `BlockquoteMarker` (`>`) and immediately following `Extra::Whitespace` tokens on each line.
    fn emit_blockquote_markers(&mut self, spec: BlockquoteEmitSpec<'_>) {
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
            let line_end =
                if pos > line_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r') {
                    pos.saturating_sub(1_usize)
                } else {
                    pos
                };
            self.emit_blockquote_line_marker(spec, line_start, line_end);
            line_start = pos.saturating_add(1_usize);
        }
        if line_start < end {
            let line_end =
                if end > line_start && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r') {
                    end.saturating_sub(1_usize)
                } else {
                    end
                };
            self.emit_blockquote_line_marker(spec, line_start, line_end);
        }
    }

    /// Locate and emit the `spec.depth`-th `>` marker on `[line_start, line_end)`.
    fn emit_blockquote_line_marker(
        &mut self,
        spec: BlockquoteEmitSpec<'_>,
        line_start: usize,
        line_end: usize,
    ) {
        /// Single-pass state while locating the target `>` marker and its trailing whitespace.
        enum BqLineState {
            /// Scanning leading spaces/tabs and earlier `>` markers.
            Seeking {
                /// Number of `>` markers seen so far on this line.
                seen: usize,
            },
            /// Target marker emitted; accumulating immediately following spaces/tabs.
            TrailingWs {
                /// Start byte offset of trailing horizontal whitespace.
                ws_start: usize,
            },
        }

        let bytes = spec.source.0.as_bytes();
        let mut cursor = line_start;
        let mut state = BqLineState::Seeking { seen: 0_usize };
        while cursor < line_end {
            let Some(&byte) = bytes.get(cursor) else {
                break;
            };
            match state {
                BqLineState::Seeking { seen } => {
                    if matches!(byte, b' ' | b'\t') {
                        cursor = cursor.saturating_add(1_usize);
                    } else if byte == b'>' {
                        let next_seen = seen.saturating_add(1_usize);
                        let marker_pos = cursor;
                        cursor = cursor.saturating_add(1_usize);
                        if next_seen == spec.depth {
                            self.push(
                                spec.owner,
                                Kind::Token(Token::BlockquoteMarker),
                                FieldCode::NO_FIELD,
                                schemas::file_span(
                                    spec.bom,
                                    SourcePos(marker_pos),
                                    SourcePos(cursor),
                                ),
                                TokenSignificance::Significant,
                            );
                            state = BqLineState::TrailingWs { ws_start: cursor };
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
                        if cursor > ws_start {
                            self.push(
                                spec.owner,
                                Kind::Extra(Extra::Whitespace),
                                FieldCode::NO_FIELD,
                                schemas::file_span(
                                    spec.bom,
                                    SourcePos(ws_start),
                                    SourcePos(cursor),
                                ),
                                TokenSignificance::Trivia,
                            );
                        }
                        return;
                    }
                }
            }
        }
        if let BqLineState::TrailingWs { ws_start } = state
            && cursor > ws_start
        {
            self.push(
                spec.owner,
                Kind::Extra(Extra::Whitespace),
                FieldCode::NO_FIELD,
                schemas::file_span(spec.bom, SourcePos(ws_start), SourcePos(cursor)),
                TokenSignificance::Trivia,
            );
        }
    }
}

/// Preorder traversal frame carrying the next sibling to visit and enclosing blockquote depth.
struct DepthFrame {
    /// Next sibling node to visit.
    next: NodeLink,
    /// Number of enclosing `Blockquote` ancestors.
    bq_depth: usize,
}

/// Lazily materialize all per-node direct lexical tokens and `KindMask` in O(N + T).
pub(in super::super) fn collect_tokens(
    nodes: &[MdNodeRecord],
    verbatim_spans: &[VerbatimSpan],
    source: MdSource<'_>,
    bom: Offset,
) -> LazyMdTokens {
    let mut collector = TokenCollector {
        raw_tokens: Vec::new(),
        token_kinds: KindMask::EMPTY,
        source,
        bom,
    };

    if let Some(root_rec) = nodes.first() {
        collector.emit_node_tokens(MdNode(0_u32), root_rec, 0_usize);
        let mut stack = Vec::with_capacity(16_usize);
        stack.push(DepthFrame {
            next: root_rec.first_child,
            bq_depth: 0_usize,
        });
        while let Some(top) = stack.last_mut() {
            let current = match top.next {
                NodeLink::None => {
                    stack.truncate(stack.len().saturating_sub(1_usize));
                    continue;
                }
                NodeLink::Node(node) => node,
            };
            let Some(rec) = nodes.get(usize::try_from(current.0).unwrap_or(usize::MAX)) else {
                top.next = NodeLink::None;
                continue;
            };
            top.next = rec.next_sibling;
            let child_depth = if rec.kind == Node::Blockquote {
                top.bq_depth.saturating_add(1_usize)
            } else {
                top.bq_depth
            };
            collector.emit_node_tokens(current, rec, child_depth);
            if rec.first_child != NodeLink::None {
                stack.push(DepthFrame {
                    next: rec.first_child,
                    bq_depth: child_depth,
                });
            }
        }
    }

    let blank_line_steps = blank_lines::emit_blank_lines(&mut collector, nodes, verbatim_spans);
    let (tokens, ranges) = blank_lines::bucket_tokens(nodes.len(), collector.raw_tokens);
    debug_assert!(
        blank_line_steps <= nodes.len().saturating_mul(2_usize).saturating_add(16_usize),
        "blank-line ownership walk must remain linear"
    );
    LazyMdTokens {
        tokens,
        ranges,
        token_kinds: collector.token_kinds,
        #[cfg(test)]
        blank_line_steps,
    }
}
