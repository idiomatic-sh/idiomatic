//! Specialized block and inline construct lowering helpers for `ArenaBuilder`.

use super::super::schemas;
use super::super::types::{MdNode, NumericFact, SourcePos, VerbatimMode, VerbatimSpan};
use super::parse::{self, ArenaBuilder};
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
    pub(super) dest_url: &'a str,
    /// Reference identifier label.
    pub(super) id: &'a str,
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
    Ordered(u64),
}

/// Open a `Heading` node, setting ATX/Setext operator, level, and raw inner text.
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
    let mut raw = "";
    if let Some(slice) = builder.source.0.get(start.0..trim_end.0) {
        raw = slice;
    }
    if raw.trim_start_matches(' ').starts_with('#') {
        BlockLower(builder).open_atx_heading(parent, level, start, trim_end);
    } else {
        BlockLower(builder).open_setext_heading(parent, level, start, trim_end);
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
            BlockLower(builder).open_fenced_code_block(parent, info.as_ref(), start, end);
        }
        CodeBlockKind::Indented => BlockLower(builder).open_indented_code_block(parent, start, end),
    }
}

/// Module-local block lowering cursor wrapping `ArenaBuilder` without splitting inherent impls.
struct BlockLower<'a, 'src>(&'a mut ArenaBuilder<'src>);

impl BlockLower<'_, '_> {
    /// Lower one ATX heading (`# ...` or `# ... #`).
    fn open_atx_heading(
        &mut self,
        parent: MdNode,
        level: i64,
        start: SourcePos,
        trim_end: SourcePos,
    ) {
        let span = schemas::file_span(self.0.bom, start, trim_end);
        let mut rec = parse::empty_record(Node::Heading, FieldCode::NO_FIELD, span);
        rec.numeric_value = NumericFact::Value(level);

        let parts = schemas::split_atx_heading(self.0.source, start.0, trim_end.0);
        let mut inner = "";
        if let Some(slice) = self
            .0
            .source
            .0
            .get(parts.content_start.0..parts.content_end.0)
        {
            inner = slice;
        }
        rec.decoded_text = self.0.intern(inner);
        rec.operator = if parts.close_end.0 > parts.close_start.0 {
            NodeOperator::Present {
                kind: schemas::token_bits(Token::AtxClose),
                field: FieldCode::NO_FIELD,
                span: schemas::file_span(self.0.bom, parts.close_start, parts.close_end),
            }
        } else {
            NodeOperator::Present {
                kind: schemas::token_bits(Token::AtxOpen),
                field: FieldCode::NO_FIELD,
                span: schemas::file_span(self.0.bom, parts.open_start, parts.open_end),
            }
        };
        let node = self.0.push_child(parent, rec);
        self.0.push_frame(node, Node::Heading);
    }

    /// Lower one Setext heading (`text\n===` or `text\n---`).
    fn open_setext_heading(
        &mut self,
        parent: MdNode,
        level: i64,
        start: SourcePos,
        trim_end: SourcePos,
    ) {
        let span = schemas::file_span(self.0.bom, start, trim_end);
        let mut rec = parse::empty_record(Node::Heading, FieldCode::NO_FIELD, span);
        rec.numeric_value = NumericFact::Value(level);

        let (u_start, u_end) = schemas::find_setext_underline(self.0.source, start.0, trim_end.0);
        let text_end = schemas::trim_trailing_newlines(self.0.source, start.0, u_start.0);
        let mut inner = "";
        if let Some(slice) = self.0.source.0.get(start.0..text_end) {
            inner = slice.trim();
        }
        rec.decoded_text = self.0.intern(inner);
        rec.operator = NodeOperator::Present {
            kind: schemas::token_bits(Token::SetextUnderline),
            field: FieldCode::NO_FIELD,
            span: schemas::file_span(self.0.bom, u_start, u_end),
        };
        let node = self.0.push_child(parent, rec);
        self.0.push_frame(node, Node::Heading);
    }

    /// Lower one `FencedCodeBlock` with opening fence metadata and info string.
    fn open_fenced_code_block(
        &mut self,
        parent: MdNode,
        info: &str,
        start: SourcePos,
        end: SourcePos,
    ) {
        let trim_end = SourcePos(schemas::trim_trailing_newlines(
            self.0.source,
            start.0,
            end.0,
        ));
        let span = schemas::file_span(self.0.bom, start, trim_end);
        let parts = schemas::split_fence_open(self.0.source, start.0, trim_end.0);
        let mut rec = parse::empty_record(Node::FencedCodeBlock, FieldCode::NO_FIELD, span);
        let fence_len = parts.fence_end.0.saturating_sub(parts.fence_start.0);
        rec.numeric_value = NumericFact::Value(i64::try_from(fence_len).unwrap_or(0_i64));
        if parts.fence_end.0 > parts.fence_start.0 {
            rec.operator = NodeOperator::Present {
                kind: schemas::token_bits(Token::CodeFence),
                field: FieldCode::NO_FIELD,
                span: schemas::file_span(
                    self.0.bom,
                    parts.fence_start,
                    SourcePos(parts.fence_start.0.saturating_add(1_usize)),
                ),
            };
        }
        let trimmed_info = info.trim();
        if !trimmed_info.is_empty() {
            rec.static_name = self.0.intern(trimmed_info);
            if let Some(first_word) = trimmed_info.split_whitespace().next() {
                rec.decoded_text = self.0.intern(first_word);
            }
        }
        let node = self.0.push_child(parent, rec);
        self.0
            .storage
            .verbatim_spans
            .push(VerbatimSpan { start, end });
        self.0.verbatim = VerbatimMode::CodeBlock;
        self.0.push_frame(node, Node::FencedCodeBlock);
    }

    /// Lower one `IndentedCodeBlock` leaf node.
    fn open_indented_code_block(&mut self, parent: MdNode, start: SourcePos, end: SourcePos) {
        let trim_indented = SourcePos(schemas::trim_trailing_blank_lines(
            self.0.source,
            start.0,
            end.0,
        ));
        let indented_span = schemas::file_span(self.0.bom, start, trim_indented);
        let rec = parse::empty_record(Node::IndentedCodeBlock, FieldCode::NO_FIELD, indented_span);
        let node = self.0.push_child(parent, rec);
        self.0.storage.verbatim_spans.push(VerbatimSpan {
            start,
            end: SourcePos(
                trim_indented
                    .0
                    .saturating_add(1_usize)
                    .min(self.0.source.0.len()),
            ),
        });
        self.0.verbatim = VerbatimMode::CodeBlock;
        self.0.push_frame(node, Node::IndentedCodeBlock);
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
        if let Some(digits) = builder.source.0.get(marker_start..pos)
            && let Ok(num) = digits.parse::<i64>()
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
        if let Some(marker_text) = builder.source.0.get(marker_start..marker_end) {
            rec.static_name = builder.intern(marker_text);
        }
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
    builder.push_frame(node, Node::ListItem);
}

/// Open `Emphasis` (`*`/`_`) or `Strong` (`**`/`__`) with its delimiter operator.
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
    builder.push_frame(node, open.kind);
}
