//! Specialized block and inline construct lowering helpers for `ArenaBuilder`.

use super::super::constants::EMPTY_TEXT;
use super::super::schemas;
use super::super::types::{
    DelimLen, ListOrdinal, MdNode, MdSlice, NumericFact, NumericVal, RefCount, SourcePos,
    VerbatimMode, VerbatimSpan,
};
use super::arena::{self, ArenaBuilder};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use pulldown_cmark::{CodeBlockKind, LinkType};
use ryo_language::FieldCode;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;

/// Bundled link or image opening metadata from `pulldown-cmark`.
#[derive(Clone, Copy)]
pub(super) struct LinkOpen<'a> {
    /// Target AST node kind (`Node::Link` or `Node::Image`).
    pub(super) kind: Node,
    /// `CommonMark` link syntactic form.
    pub(super) link_type: LinkType,
    /// Destination URL.
    pub(super) dest_url: MdSlice<'a>,
    /// Reference identifier label.
    pub(super) id: MdSlice<'a>,
    /// Inclusive start byte offset in BOM-stripped source.
    pub(super) start: SourcePos,
    /// Exclusive end byte offset in BOM-stripped source.
    pub(super) end: SourcePos,
}

/// Starting ordinal of a Markdown list.
#[derive(Clone, Copy)]
pub(super) enum ListStart {
    /// Unordered bullet list.
    Unordered,
    /// Ordered list beginning at this numeric value.
    Ordered(ListOrdinal),
}

/// Open a `Heading` node, setting ATX/Setext operator, level, and raw inner text.
pub(super) fn open_heading(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    level: NumericVal,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_newlines(
        builder.source,
        start.0,
        end.0,
    ));
    let mut raw = EMPTY_TEXT;
    if let Some(slice) = builder.source.0.get(start.0..trim_end.0) {
        raw = slice;
    }
    if raw.trim_start_matches(' ').starts_with('#') {
        open_atx_heading(builder, parent, level, start, trim_end);
    } else {
        open_setext_heading(builder, parent, level, start, trim_end);
    }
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
            open_fenced_code_block(builder, parent, MdSlice(info.as_ref()), start, end);
        }
        CodeBlockKind::Indented => open_indented_code_block(builder, parent, start, end),
    }
}

/// Lower one ATX heading (`# ...` or `# ... #`).
pub(super) fn open_atx_heading(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    level: NumericVal,
    start: SourcePos,
    trim_end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = arena::empty_record(Node::Heading, FieldCode::NO_FIELD, span);
    rec.numeric_value = NumericFact::Value(level);

    let parts = schemas::split_atx_heading(builder.source, start.0, trim_end.0);
    let mut inner = EMPTY_TEXT;
    if let Some(slice) = builder
        .source
        .0
        .get(parts.content_start.0..parts.content_end.0)
    {
        inner = slice;
    }
    rec.decoded_text = builder.intern(MdSlice(inner));
    rec.operator = if parts.close_end.0 > parts.close_start.0 {
        NodeOperator::Present {
            kind: schemas::token_bits(Token::AtxClose),
            field: FieldCode::NO_FIELD,
            span: schemas::file_span(builder.bom, parts.close_start, parts.close_end),
        }
    } else {
        NodeOperator::Present {
            kind: schemas::token_bits(Token::AtxOpen),
            field: FieldCode::NO_FIELD,
            span: schemas::file_span(builder.bom, parts.open_start, parts.open_end),
        }
    };
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, Node::Heading);
}

/// Lower one Setext heading (`text\n===` or `text\n---`).
pub(super) fn open_setext_heading(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    level: NumericVal,
    start: SourcePos,
    trim_end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = arena::empty_record(Node::Heading, FieldCode::NO_FIELD, span);
    rec.numeric_value = NumericFact::Value(level);

    let (u_start, u_end) = schemas::find_setext_underline(builder.source, start.0, trim_end.0);
    let text_end = schemas::trim_trailing_newlines(builder.source, start.0, u_start.0);
    let mut inner = EMPTY_TEXT;
    if let Some(slice) = builder.source.0.get(start.0..text_end) {
        inner = slice.trim();
    }
    rec.decoded_text = builder.intern(MdSlice(inner));
    rec.operator = NodeOperator::Present {
        kind: schemas::token_bits(Token::SetextUnderline),
        field: FieldCode::NO_FIELD,
        span: schemas::file_span(builder.bom, u_start, u_end),
    };
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, Node::Heading);
}

/// Lower one `FencedCodeBlock` with opening fence metadata and info string.
pub(super) fn open_fenced_code_block(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    info: MdSlice<'_>,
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
    let mut rec = arena::empty_record(Node::FencedCodeBlock, FieldCode::NO_FIELD, span);
    let fence_len = parts.fence_end.0.saturating_sub(parts.fence_start.0);
    rec.numeric_value = NumericFact::Value(NumericVal(schemas::usize_to_i64(fence_len)));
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
    let trimmed_info = info.0.trim();
    if !trimmed_info.is_empty() {
        rec.static_name = builder.intern(MdSlice(trimmed_info));
        if let Some(first_word) = trimmed_info.split_whitespace().next() {
            rec.decoded_text = builder.intern(MdSlice(first_word));
        }
    }
    let node = builder.push_child(parent, rec);
    builder
        .storage
        .verbatim_spans
        .push(VerbatimSpan { start, end });
    builder.verbatim = VerbatimMode::CodeBlock;
    builder.push_frame(node, Node::FencedCodeBlock);
}

/// Lower one `IndentedCodeBlock` leaf node.
pub(super) fn open_indented_code_block(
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
    let rec = arena::empty_record(Node::IndentedCodeBlock, FieldCode::NO_FIELD, indented_span);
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
    builder.verbatim = VerbatimMode::CodeBlock;
    builder.push_frame(node, Node::IndentedCodeBlock);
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
    let mut rec = arena::empty_record(Node::List, FieldCode::NO_FIELD, span);
    if let ListStart::Ordered(first_num) = ordered_start {
        rec.numeric_value = NumericFact::Value(schemas::u64_to_numeric(first_num.0));
    }
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, Node::List);
}

/// Open a `ListItem` node, setting its bullet/ordered marker operator and numeric ordinal.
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
    let mut rec = arena::empty_record(Node::ListItem, FieldCode::from(Field::Item), span);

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
        if let Some(digits) = builder.source.0.get(marker_start..pos)
            && let Ok(num) = digits.parse::<i64>()
        {
            rec.numeric_value = NumericFact::Value(NumericVal(num));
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
        if let Some(marker_text) = builder.source.0.get(marker_start..marker_end) {
            rec.static_name = builder.intern(MdSlice(marker_text));
        }
        let op_span = schemas::file_span(builder.bom, SourcePos(op_start), SourcePos(op_end));
        rec.operator = NodeOperator::Present {
            kind: schemas::token_bits(marker_kind),
            field: FieldCode::NO_FIELD,
            span: op_span,
        };
        let parent_idx = schemas::u32_to_usize(parent.0);
        if let Some(list_rec) = builder.storage.nodes.get_mut(parent_idx)
            && list_rec.kind == Node::List
            && list_rec.operator == NodeOperator::Absent
        {
            list_rec.operator = rec.operator;
            list_rec.static_name = rec.static_name;
        }
    }

    let node = builder.push_child(parent, rec);
    builder.push_frame(node, Node::ListItem);
}

/// Open `Emphasis` (`*`/`_`) or `Strong` (`**`/`__`) with its delimiter operator.
pub(super) fn open_delimited_inline(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    node_kind: Node,
    delim_kind: Token,
    delim_len: DelimLen,
    start: SourcePos,
    end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, end);
    let mut rec = arena::empty_record(node_kind, FieldCode::NO_FIELD, span);
    let open_end = start.0.saturating_add(delim_len.0).min(end.0);
    if open_end > start.0 {
        let delim_span = schemas::file_span(builder.bom, start, SourcePos(open_end));
        rec.operator = NodeOperator::Present {
            kind: schemas::token_bits(delim_kind),
            field: FieldCode::NO_FIELD,
            span: delim_span,
        };
        if let Some(slice) = builder.source.0.get(start.0..open_end) {
            rec.static_name = builder.intern(MdSlice(slice));
        }
    }
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, node_kind);
}

/// Open a `Link` or `Image` node, recording URL, link type operator, reference label, and ref count.
pub(super) fn open_link_or_image(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    open: LinkOpen<'_>,
) {
    let span = schemas::file_span(builder.bom, open.start, open.end);
    let mut rec = arena::empty_record(open.kind, FieldCode::NO_FIELD, span);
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
    ) && !open.id.0.is_empty()
    {
        let norm = schemas::normalize_label(open.id.0);
        rec.qualified_name = builder.intern(MdSlice(&norm.0));
        let count = builder
            .storage
            .link_ref_counts
            .entry(norm)
            .or_insert(RefCount(0_i64));
        count.0 += 1_i64;
    }
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, open.kind);
}
