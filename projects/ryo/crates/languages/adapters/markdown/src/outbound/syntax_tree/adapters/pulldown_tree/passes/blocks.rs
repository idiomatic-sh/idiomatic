//! Specialized block and inline construct lowering helpers for `ArenaBuilder`.

use super::super::schemas;
use super::super::types::{AtxParts, MdNode, NumericFact, SourcePos, VerbatimMode, VerbatimSpan};
use super::parse::{self, ArenaBuilder};
use super::tokens::{self, LineEmitSpec};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use pulldown_cmark::{CodeBlockKind, LinkType};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use ryo_language::{FieldCode, TokenDemand};

/// Bundled link or image opening metadata from `pulldown-cmark`.
#[derive(Clone, Copy)]
pub(super) struct LinkOpen<'a> {
    /// Target AST node kind (`Node::Link` or `Node::Image`).
    pub(super) kind: Node,
    /// `CommonMark` link syntactic form.
    pub(super) link_type: LinkType,
    /// Destination URL.
    pub(super) dest_url: &'a str,
    /// Reference identifier label.
    pub(super) id: &'a str,
    /// Inclusive start byte offset in BOM-stripped source.
    pub(super) start: SourcePos,
    /// Exclusive end byte offset in BOM-stripped source.
    pub(super) end: SourcePos,
}

/// Whether an ATX heading ends with an explicit closing `#` sequence.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AtxClosing {
    /// Open ATX heading (`# Title`).
    Open,
    /// Closed ATX heading (`# Title #`).
    Closed,
}

/// Starting ordinal of a Markdown list.
#[derive(Clone, Copy)]
pub(super) enum ListStart {
    /// Unordered bullet list.
    Unordered,
    /// Ordered list beginning at this numeric value.
    Ordered(u64),
}

/// Open a `Heading` node, setting ATX/Setext operator, level, raw inner text, and delimiter tokens.
pub(super) fn open_heading(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    level: i64,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_newlines(
        builder.source,
        start.0,
        end.0,
    ));
    let raw = builder.source.0.get(start.0..trim_end.0).unwrap_or_default();
    if raw.trim_start_matches(' ').starts_with('#') {
        open_atx_heading(builder, parent, level, start, trim_end);
    } else {
        open_setext_heading(builder, parent, level, start, trim_end);
    }
}

/// Lower one ATX heading (`# ...` or `# ... #`).
fn open_atx_heading(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    level: i64,
    start: SourcePos,
    trim_end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = parse::empty_record(Node::Heading, FieldCode::NO_FIELD, span);
    rec.numeric_value = NumericFact::Value(level);

    let parts = schemas::split_atx_heading(builder.source, start.0, trim_end.0);
    let inner = builder
        .source
        .0
        .get(parts.content_start.0..parts.content_end.0)
        .unwrap_or_default();
    rec.decoded_text = builder.intern(inner);
    let closing = if parts.close_end.0 > parts.close_start.0 {
        AtxClosing::Closed
    } else {
        AtxClosing::Open
    };
    rec.operator = match closing {
        AtxClosing::Closed => NodeOperator::Present {
            kind: schemas::token_bits(Token::AtxClose),
            field: FieldCode::NO_FIELD,
            span: schemas::file_span(builder.bom, parts.close_start, parts.close_end),
        },
        AtxClosing::Open => NodeOperator::Present {
            kind: schemas::token_bits(Token::AtxOpen),
            field: FieldCode::NO_FIELD,
            span: schemas::file_span(builder.bom, parts.open_start, parts.open_end),
        },
    };
    let node = builder.push_child(parent, rec);
    if builder.demand == TokenDemand::WithTokens {
        emit_atx_heading_tokens(builder, node, &parts, closing);
    }
    builder.push_frame(node, Node::Heading);
}

/// Emit delimiter and horizontal-whitespace tokens for one ATX heading.
fn emit_atx_heading_tokens(
    builder: &mut ArenaBuilder<'_>,
    node: MdNode,
    parts: &AtxParts,
    closing: AtxClosing,
) {
    tokens::push_token(
        builder.storage,
        &mut builder.token_kinds,
        node,
        Kind::Token(Token::AtxOpen),
        FieldCode::NO_FIELD,
        schemas::file_span(builder.bom, parts.open_start, parts.open_end),
        TokenSignificance::Significant,
    );
    if parts.content_start.0 > parts.open_end.0 {
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            node,
            Kind::Extra(Extra::Whitespace),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, parts.open_end, parts.content_start),
            TokenSignificance::Trivia,
        );
    }
    if closing == AtxClosing::Closed {
        if parts.close_start.0 > parts.content_end.0 {
            tokens::push_token(
                builder.storage,
                &mut builder.token_kinds,
                node,
                Kind::Extra(Extra::Whitespace),
                FieldCode::NO_FIELD,
                schemas::file_span(builder.bom, parts.content_end, parts.close_start),
                TokenSignificance::Trivia,
            );
        }
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            node,
            Kind::Token(Token::AtxClose),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, parts.close_start, parts.close_end),
            TokenSignificance::Significant,
        );
    }
}

/// Lower one Setext heading (`text\n===` or `text\n---`).
fn open_setext_heading(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    level: i64,
    start: SourcePos,
    trim_end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = parse::empty_record(Node::Heading, FieldCode::NO_FIELD, span);
    rec.numeric_value = NumericFact::Value(level);

    let (u_start, u_end) = schemas::find_setext_underline(builder.source, start.0, trim_end.0);
    let text_end = schemas::trim_trailing_newlines(builder.source, start.0, u_start.0);
    let inner = builder
        .source
        .0
        .get(start.0..text_end)
        .unwrap_or_default()
        .trim();
    rec.decoded_text = builder.intern(inner);
    rec.operator = NodeOperator::Present {
        kind: schemas::token_bits(Token::SetextUnderline),
        field: FieldCode::NO_FIELD,
        span: schemas::file_span(builder.bom, u_start, u_end),
    };
    let node = builder.push_child(parent, rec);
    if builder.demand == TokenDemand::WithTokens {
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            node,
            Kind::Token(Token::SetextUnderline),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, u_start, u_end),
            TokenSignificance::Significant,
        );
    }
    builder.push_frame(node, Node::Heading);
}

/// Open a `FencedCodeBlock` or `IndentedCodeBlock` leaf node.
pub(super) fn open_code_block(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    kind: CodeBlockKind<'_>,
    start: SourcePos,
    end: SourcePos,
) {
    match kind {
        CodeBlockKind::Fenced(info) => {
            open_fenced_code_block(builder, parent, info.as_ref(), start, end);
        }
        CodeBlockKind::Indented => open_indented_code_block(builder, parent, start, end),
    }
}

/// Lower one `FencedCodeBlock` with opening/closing fence, info string, and body lines.
fn open_fenced_code_block(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    info: &str,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_newlines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let parts = schemas::split_fence_open(builder.source, start.0, trim_end.0);
    let mut rec = parse::empty_record(Node::FencedCodeBlock, FieldCode::NO_FIELD, span);
    let fence_len = parts.fence_end.0.saturating_sub(parts.fence_start.0);
    rec.numeric_value = NumericFact::Value(i64::try_from(fence_len).unwrap_or(0_i64));
    if parts.fence_end.0 > parts.fence_start.0 {
        rec.operator = NodeOperator::Present {
            kind: schemas::token_bits(Token::CodeFence),
            field: FieldCode::NO_FIELD,
            span: schemas::file_span(
                builder.bom,
                parts.fence_start,
                SourcePos(parts.fence_start.0.saturating_add(1_usize)),
            ),
        };
    }
    let trimmed_info = info.trim();
    if !trimmed_info.is_empty() {
        rec.static_name = builder.intern(trimmed_info);
        if let Some(first_word) = trimmed_info.split_whitespace().next() {
            rec.decoded_text = builder.intern(first_word);
        }
    }
    let node = builder.push_child(parent, rec);
    builder
        .storage
        .verbatim_spans
        .push(VerbatimSpan { start, end });
    if builder.demand == TokenDemand::WithTokens {
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            node,
            Kind::Token(Token::CodeFence),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, parts.fence_start, parts.fence_end),
            TokenSignificance::Significant,
        );
        if parts.info_end.0 > parts.info_start.0 {
            tokens::push_token(
                builder.storage,
                &mut builder.token_kinds,
                node,
                Kind::Token(Token::InfoString),
                FieldCode::NO_FIELD,
                schemas::file_span(builder.bom, parts.info_start, parts.info_end),
                TokenSignificance::Significant,
            );
        }
        let body_end =
            emit_closing_fence_if_present(builder, node, parts.after_open_line.0, trim_end.0);
        tokens::emit_lines_as(
            builder.storage,
            &mut builder.token_kinds,
            LineEmitSpec {
                owner: node,
                source: builder.source,
                bom: builder.bom,
                start: parts.after_open_line,
                end: SourcePos(body_end),
                kind: Token::CodeLine,
            },
        );
    }
    builder.verbatim = VerbatimMode::CodeBlock;
    builder.push_frame(node, Node::FencedCodeBlock);
}

/// Lower one `IndentedCodeBlock` leaf node.
fn open_indented_code_block(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_indented = SourcePos(schemas::trim_trailing_blank_lines(
        builder.source,
        start.0,
        end.0,
    ));
    let indented_span = schemas::file_span(builder.bom, start, trim_indented);
    let rec = parse::empty_record(Node::IndentedCodeBlock, FieldCode::NO_FIELD, indented_span);
    let node = builder.push_child(parent, rec);
    builder.storage.verbatim_spans.push(VerbatimSpan {
        start,
        end: SourcePos(
            trim_indented
                .0
                .saturating_add(1_usize)
                .min(builder.source.0.len()),
        ),
    });
    if builder.demand == TokenDemand::WithTokens {
        tokens::emit_lines_as(
            builder.storage,
            &mut builder.token_kinds,
            LineEmitSpec {
                owner: node,
                source: builder.source,
                bom: builder.bom,
                start,
                end: trim_indented,
                kind: Token::CodeLine,
            },
        );
    }
    builder.verbatim = VerbatimMode::CodeBlock;
    builder.push_frame(node, Node::IndentedCodeBlock);
}

/// Check if the last line of a fenced code block is a closing fence; emit `CodeFence` and return body end.
fn emit_closing_fence_if_present(
    builder: &mut ArenaBuilder<'_>,
    owner: MdNode,
    body_start: usize,
    trim_end: usize,
) -> usize {
    if trim_end <= body_start {
        return trim_end;
    }
    let bytes = builder.source.0.as_bytes();
    let mut line_start = trim_end;
    while line_start > body_start && bytes.get(line_start.saturating_sub(1_usize)) != Some(&b'\n')
    {
        line_start -= 1_usize;
    }
    let line = builder.source.0.get(line_start..trim_end).unwrap_or_default();
    let trimmed = line.trim();
    let is_close = trimmed.len() >= 3_usize
        && (trimmed.bytes().all(|byte| byte == b'`')
            || trimmed.bytes().all(|byte| byte == b'~'));
    if is_close {
        let lead = line.len().saturating_sub(line.trim_start().len());
        let f_start = line_start.saturating_add(lead);
        let f_end = f_start.saturating_add(trimmed.len());
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            owner,
            Kind::Token(Token::CodeFence),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, SourcePos(f_start), SourcePos(f_end)),
            TokenSignificance::Significant,
        );
        line_start
    } else {
        trim_end
    }
}

/// Open a `List` container node.
pub(super) fn open_list(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    ordered_start: ListStart,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = parse::empty_record(Node::List, FieldCode::NO_FIELD, span);
    if let ListStart::Ordered(first_num) = ordered_start {
        rec.numeric_value = NumericFact::Value(i64::try_from(first_num).unwrap_or(i64::MAX));
    }
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, Node::List);
}

/// Open a `ListItem` node, setting its bullet/ordered marker operator, numeric ordinal, and marker tokens.
pub(super) fn open_list_item(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = parse::empty_record(Node::ListItem, FieldCode::from(Field::Item), span);

    let bytes = builder.source.0.as_bytes();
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
    let (marker_end, op_start, op_end, marker_kind) = if is_ordered {
        while pos < line_end && bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1_usize;
        }
        if let Ok(num) = builder
            .source
            .0
            .get(marker_start..pos)
            .unwrap_or_default()
            .parse::<i64>()
        {
            rec.numeric_value = NumericFact::Value(num);
        }
        let delim_start = pos;
        if pos < line_end && matches!(bytes.get(pos), Some(b'.' | b')')) {
            pos += 1_usize;
        }
        (pos, delim_start, pos, Token::OrderedMarker)
    } else if pos < line_end && matches!(bytes.get(pos), Some(b'-' | b'*' | b'+')) {
        pos += 1_usize;
        (pos, marker_start, pos, Token::BulletMarker)
    } else {
        (pos, marker_start, pos, Token::BulletMarker)
    };

    if marker_end > marker_start {
        let marker_text = builder
            .source
            .0
            .get(marker_start..marker_end)
            .unwrap_or_default();
        rec.static_name = builder.intern(marker_text);
        let op_span = schemas::file_span(builder.bom, SourcePos(op_start), SourcePos(op_end));
        rec.operator = NodeOperator::Present {
            kind: schemas::token_bits(marker_kind),
            field: FieldCode::NO_FIELD,
            span: op_span,
        };
        let parent_idx = usize::try_from(parent.0).unwrap_or(usize::MAX);
        if let Some(list_rec) = builder.storage.nodes.get_mut(parent_idx)
            && list_rec.kind == Node::List
            && list_rec.operator == NodeOperator::Absent
        {
            list_rec.operator = rec.operator;
            list_rec.static_name = rec.static_name;
        }
    }

    let node = builder.push_child(parent, rec);
    if builder.demand == TokenDemand::WithTokens && marker_end > marker_start {
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            node,
            Kind::Token(marker_kind),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, SourcePos(marker_start), SourcePos(marker_end)),
            TokenSignificance::Significant,
        );
        let ws_start = marker_end;
        let mut ws_end = ws_start;
        while ws_end < line_end && matches!(bytes.get(ws_end), Some(b' ' | b'\t')) {
            ws_end += 1_usize;
        }
        if ws_end > ws_start {
            tokens::push_token(
                builder.storage,
                &mut builder.token_kinds,
                node,
                Kind::Extra(Extra::Whitespace),
                FieldCode::NO_FIELD,
                schemas::file_span(builder.bom, SourcePos(ws_start), SourcePos(ws_end)),
                TokenSignificance::Trivia,
            );
        }
    }
    builder.push_frame(node, Node::ListItem);
}

/// Open `Emphasis` (`*`/`_`) or `Strong` (`**`/`__`) with delimiter operator and tokens.
pub(super) fn open_delimited_inline(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    node_kind: Node,
    delim_kind: Token,
    delim_len: usize,
    start: SourcePos,
    end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, end);
    let mut rec = parse::empty_record(node_kind, FieldCode::NO_FIELD, span);
    let open_end = start.0.saturating_add(delim_len).min(end.0);
    if open_end > start.0 {
        let delim_span = schemas::file_span(builder.bom, start, SourcePos(open_end));
        rec.operator = NodeOperator::Present {
            kind: schemas::token_bits(delim_kind),
            field: FieldCode::NO_FIELD,
            span: delim_span,
        };
        if let Some(slice) = builder.source.0.get(start.0..open_end) {
            rec.static_name = builder.intern(slice);
        }
    }
    let node = builder.push_child(parent, rec);
    if builder.demand == TokenDemand::WithTokens && open_end > start.0 {
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            node,
            Kind::Token(delim_kind),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, start, SourcePos(open_end)),
            TokenSignificance::Significant,
        );
        let close_start = end.0.saturating_sub(delim_len).max(open_end);
        if end.0 > close_start {
            tokens::push_token(
                builder.storage,
                &mut builder.token_kinds,
                node,
                Kind::Token(delim_kind),
                FieldCode::NO_FIELD,
                schemas::file_span(builder.bom, SourcePos(close_start), end),
                TokenSignificance::Significant,
            );
        }
    }
    builder.push_frame(node, node_kind);
}

/// Open a `Link` or `Image` node, recording URL, link type operator, reference label, and ref count.
pub(super) fn open_link_or_image(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    open: LinkOpen<'_>,
) {
    let span = schemas::file_span(builder.bom, open.start, open.end);
    let mut rec = parse::empty_record(open.kind, FieldCode::NO_FIELD, span);
    rec.static_name = builder.intern(open.dest_url);
    let form_tok = schemas::link_type_token(open.link_type);
    let op_end = open.start.0.saturating_add(1_usize).min(open.end.0);
    rec.operator = NodeOperator::Present {
        kind: schemas::token_bits(form_tok),
        field: FieldCode::NO_FIELD,
        span: schemas::file_span(builder.bom, open.start, SourcePos(op_end)),
    };
    if matches!(
        open.link_type,
        LinkType::Reference
            | LinkType::ReferenceUnknown
            | LinkType::Collapsed
            | LinkType::CollapsedUnknown
            | LinkType::Shortcut
            | LinkType::ShortcutUnknown
    ) && !open.id.is_empty()
    {
        let norm = schemas::normalize_label(open.id);
        rec.qualified_name = builder.intern(&norm);
        *builder.storage.link_ref_counts.entry(norm).or_insert(0_i64) += 1_i64;
    }
    let node = builder.push_child(parent, rec);
    if builder.demand == TokenDemand::WithTokens {
        emit_link_tokens(builder, node, open.link_type, open.start, open.end);
    }
    builder.push_frame(node, open.kind);
}

/// Emit raw `LinkLabel` (`[...]`) token for bracketed links/images.
fn emit_link_tokens(
    builder: &mut ArenaBuilder<'_>,
    owner: MdNode,
    link_type: LinkType,
    start: SourcePos,
    end: SourcePos,
) {
    if matches!(link_type, LinkType::Autolink | LinkType::Email) {
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            owner,
            Kind::Token(Token::LinkDest),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, start, end),
            TokenSignificance::Significant,
        );
        return;
    }
    let raw = builder.source.0.get(start.0..end.0).unwrap_or_default();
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
            tokens::push_token(
                builder.storage,
                &mut builder.token_kinds,
                owner,
                Kind::Token(Token::LinkLabel),
                FieldCode::NO_FIELD,
                schemas::file_span(builder.bom, SourcePos(lbl_start), SourcePos(lbl_end)),
                TokenSignificance::Significant,
            );
        }
    }
}

/// Emit `TableDelimiterRow` token on `Table` (the second line of the table).
pub(super) fn emit_table_delimiter_token(
    builder: &mut ArenaBuilder<'_>,
    owner: MdNode,
    start: SourcePos,
    end: SourcePos,
) {
    if builder.demand != TokenDemand::WithTokens {
        return;
    }
    let bytes = builder.source.0.as_bytes();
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
    let delim_end = if pos > delim_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r')
    {
        pos.saturating_sub(1_usize)
    } else {
        pos
    };
    if delim_end > delim_start {
        tokens::push_token(
            builder.storage,
            &mut builder.token_kinds,
            owner,
            Kind::Token(Token::TableDelimiterRow),
            FieldCode::NO_FIELD,
            schemas::file_span(builder.bom, SourcePos(delim_start), SourcePos(delim_end)),
            TokenSignificance::Significant,
        );
    }
}
