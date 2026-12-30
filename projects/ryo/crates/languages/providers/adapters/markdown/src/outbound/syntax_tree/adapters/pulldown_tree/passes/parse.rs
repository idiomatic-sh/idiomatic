//! Single-pass `pulldown-cmark` AST and lexical-token arena construction in `MdStorage`.

use super::super::constants::{
    EMPTY_TEXT, HARD_BREAK_TEXT, SOFT_BREAK_TEXT, SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES,
};
use super::super::schemas;
use super::super::types::{
    DelimLen, HtmlTagMatch, ListOrdinal, MdNode, MdSlice, MdSource, MdStorage, NodeLink,
    NumericFact, NumericVal, PendingLinkDef, ReadCount, RefCount, SourceLen, SourcePos,
    TableColumns, TextBytePos, TextRange, VerbatimMode, VerbatimSpan,
};
use super::arena::{self, ArenaBuilder};
use super::blocks::{self, LinkOpen, ListStart};
use super::finish;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{FieldCode, Offset};

/// Reset worker storage between files while keeping retained capacities bounded.
pub(in super::super) fn reset_storage(storage: &mut MdStorage) {
    storage.nodes.clear();
    storage.text_buf.0.clear();
    storage.open_stack.clear();
    storage.verbatim_spans.clear();
    storage.link_ref_counts.clear();
    storage.footnote_ref_counts.clear();
    storage.link_defs.clear();
    #[cfg(test)]
    {
        storage.link_def_steps.0 = 0_usize;
    }

    storage.nodes.shrink_to(SOFT_CAP_NODES);
    storage.text_buf.0.shrink_to(SOFT_CAP_TEXT_BYTES);
    storage.open_stack.shrink_to(64_usize);
    storage.verbatim_spans.shrink_to(64_usize);
    storage.link_ref_counts.shrink_to(64_usize);
    storage.footnote_ref_counts.shrink_to(32_usize);
    storage.link_defs.shrink_to(64_usize);
}

/// Parse `source` with `pulldown-cmark` into `storage` and return the absent AST-kind mask.
pub(in super::super) fn parse_document(
    storage: &mut MdStorage,
    source: MdSource<'_>,
    full_len: SourceLen,
    bom: Offset,
) -> KindMask {
    let mut builder = ArenaBuilder {
        storage,
        source,
        bom,
        verbatim: VerbatimMode::Normal,
    };
    builder.prepare_root(full_len);

    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_GFM;
    let mut iter = Parser::new_ext(source.0, options).into_offset_iter();

    for (event, range) in iter.by_ref() {
        let start = SourcePos(range.start);
        let end = SourcePos(range.end);
        match event {
            Event::Start(tag) => handle_start(&mut builder, tag, start, end),
            Event::End(tag_end) => handle_end(&mut builder, tag_end),
            Event::Text(text) => handle_text(&mut builder, MdSlice(text.as_ref()), start, end),
            Event::Code(code) => {
                handle_inline_code(&mut builder, MdSlice(code.as_ref()), start, end);
            }
            Event::Html(html) => {
                if builder.verbatim != VerbatimMode::HtmlBlock {
                    handle_inline_html(&mut builder, MdSlice(html.as_ref()), start, end);
                }
            }
            Event::InlineHtml(html) => {
                handle_inline_html(&mut builder, MdSlice(html.as_ref()), start, end);
            }
            Event::SoftBreak => {
                handle_leaf(
                    &mut builder,
                    Node::SoftBreak,
                    start,
                    end,
                    MdSlice(SOFT_BREAK_TEXT),
                );
            }
            Event::HardBreak => {
                handle_leaf(
                    &mut builder,
                    Node::HardBreak,
                    start,
                    end,
                    MdSlice(HARD_BREAK_TEXT),
                );
            }
            Event::Rule => handle_rule(&mut builder, start, end),
            Event::FootnoteReference(label) => {
                handle_footnote_ref(&mut builder, MdSlice(label.as_ref()), start, end);
            }
            Event::TaskListMarker(_) => {
                handle_leaf(
                    &mut builder,
                    Node::TaskMarker,
                    start,
                    end,
                    MdSlice(EMPTY_TEXT),
                );
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                handle_text(&mut builder, MdSlice(text.as_ref()), start, end);
            }
        }
    }

    for (label, def) in iter.reference_definitions().iter() {
        let dest = builder.intern(MdSlice(def.dest.as_ref()));
        builder.storage.link_defs.push(PendingLinkDef {
            label: schemas::normalize_label(label),
            dest,
            start: SourcePos(def.span.start),
            end: SourcePos(def.span.end),
        });
    }

    finish::finish_document(builder)
}

/// Handle `Event::Start(tag)` by delegating to block and inline opening helpers.
pub(super) fn handle_start(
    builder: &mut ArenaBuilder<'_>,
    tag: Tag<'_>,
    start: SourcePos,
    end: SourcePos,
) {
    let parent = builder.current_parent();
    match tag {
        Tag::Paragraph => open_simple_block(builder, parent, Node::Paragraph, start, end),
        Tag::Heading { level, .. } => {
            blocks::open_heading(
                builder,
                parent,
                schemas::heading_level_num(level),
                start,
                end,
            );
        }
        Tag::BlockQuote(_) => open_blockquote(builder, parent, start, end),
        Tag::CodeBlock(kind) => blocks::open_code_block(builder, parent, kind, start, end),
        Tag::HtmlBlock => open_html_block(builder, parent, start, end),
        Tag::MetadataBlock(_) => open_front_matter(builder, parent, start, end),
        Tag::List(ordered_start) => {
            let start_kind = match ordered_start {
                Some(num) => ListStart::Ordered(ListOrdinal(num)),
                None => ListStart::Unordered,
            };
            blocks::open_list(builder, parent, start_kind, start, end);
        }
        Tag::Item => blocks::open_list_item(builder, parent, start, end),
        Tag::FootnoteDefinition(label) => {
            open_footnote_definition(builder, parent, MdSlice(label.as_ref()), start, end);
        }
        Tag::Table(alignments) => {
            open_table(builder, parent, TableColumns(alignments.len()), start, end);
        }
        Tag::TableHead => {
            open_table_row(builder, parent, Node::TableHead, Field::Header, start, end);
        }
        Tag::TableRow => open_table_row(builder, parent, Node::TableRow, Field::Row, start, end),
        Tag::TableCell => open_table_cell(builder, parent, start, end),
        Tag::Emphasis => blocks::open_delimited_inline(
            builder,
            parent,
            Node::Emphasis,
            Token::EmphasisDelim,
            DelimLen(1_usize),
            start,
            end,
        ),
        Tag::Strong => blocks::open_delimited_inline(
            builder,
            parent,
            Node::Strong,
            Token::StrongDelim,
            DelimLen(2_usize),
            start,
            end,
        ),
        Tag::Strikethrough => open_simple_inline(builder, parent, Node::Strikethrough, start, end),
        Tag::Link {
            link_type,
            dest_url,
            id,
            ..
        } => blocks::open_link_or_image(
            builder,
            parent,
            LinkOpen {
                kind: Node::Link,
                link_type,
                dest_url: MdSlice(dest_url.as_ref()),
                id: MdSlice(id.as_ref()),
                start,
                end,
            },
        ),
        Tag::Image {
            link_type,
            dest_url,
            id,
            ..
        } => blocks::open_link_or_image(
            builder,
            parent,
            LinkOpen {
                kind: Node::Image,
                link_type,
                dest_url: MdSlice(dest_url.as_ref()),
                id: MdSlice(id.as_ref()),
                start,
                end,
            },
        ),
        Tag::DefinitionList
        | Tag::DefinitionListTitle
        | Tag::DefinitionListDefinition
        | Tag::Superscript
        | Tag::Subscript => open_simple_inline(builder, parent, Node::Paragraph, start, end),
    }
}

/// Open a simple block container whose span trims trailing blank lines.
pub(super) fn open_simple_block(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    kind: Node,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let node = builder.push_child(parent, arena::empty_record(kind, FieldCode::NO_FIELD, span));
    builder.push_frame(node, kind);
}

/// Open a simple inline container preserving its exact source span.
pub(super) fn open_simple_inline(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    kind: Node,
    start: SourcePos,
    end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, end);
    let node = builder.push_child(parent, arena::empty_record(kind, FieldCode::NO_FIELD, span));
    builder.push_frame(node, kind);
}

/// Open a `Blockquote` container node.
pub(super) fn open_blockquote(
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
    let node = builder.push_child(
        parent,
        arena::empty_record(Node::Blockquote, FieldCode::NO_FIELD, span),
    );
    builder.push_frame(node, Node::Blockquote);
}

/// Open a `FootnoteDefinition` container node.
pub(super) fn open_footnote_definition(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    label: MdSlice<'_>,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = arena::empty_record(Node::FootnoteDefinition, FieldCode::NO_FIELD, span);
    let norm = schemas::normalize_label(label.0);
    rec.static_name = builder.intern(MdSlice(&norm.0));
    rec.binding_reads = ReadCount::Count(RefCount(0_i64));
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, Node::FootnoteDefinition);
}

/// Open a GFM `Table` container node with its column count.
pub(super) fn open_table(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    columns: TableColumns,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = arena::empty_record(Node::Table, FieldCode::NO_FIELD, span);
    rec.numeric_value = NumericFact::Value(NumericVal(schemas::usize_to_i64(columns.0)));
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, Node::Table);
}

/// Open a `TableCell` container node.
pub(super) fn open_table_cell(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    start: SourcePos,
    end: SourcePos,
) {
    let span = schemas::file_span(builder.bom, start, end);
    let node = builder.push_child(
        parent,
        arena::empty_record(Node::TableCell, FieldCode::from(Field::Cell), span),
    );
    builder.push_frame(node, Node::TableCell);
}

/// Open a raw `HtmlBlock` leaf node.
pub(super) fn open_html_block(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_newlines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = arena::empty_record(Node::HtmlBlock, FieldCode::NO_FIELD, span);
    if let Some(raw) = builder.source.0.get(start.0..trim_end.0)
        && let HtmlTagMatch::Element(tag_name) = schemas::opening_html_tag_name(raw)
    {
        rec.static_name = builder.intern_ascii_lowercase(MdSlice(tag_name.0));
    }
    let node = builder.push_child(parent, rec);
    builder
        .storage
        .verbatim_spans
        .push(VerbatimSpan { start, end });
    builder.verbatim = VerbatimMode::HtmlBlock;
    builder.push_frame(node, Node::HtmlBlock);
}

/// Open a YAML `FrontMatter` leaf node.
pub(super) fn open_front_matter(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_newlines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = arena::empty_record(Node::FrontMatter, FieldCode::NO_FIELD, span);
    let mut raw = EMPTY_TEXT;
    if let Some(slice) = builder.source.0.get(start.0..trim_end.0) {
        raw = slice;
    }
    rec.static_name = builder.intern(MdSlice(raw));
    let node = builder.push_child(parent, rec);
    builder
        .storage
        .verbatim_spans
        .push(VerbatimSpan { start, end });
    builder.verbatim = VerbatimMode::FrontMatter;
    builder.push_frame(node, Node::FrontMatter);
}

/// Open a `TableHead` or `TableRow` container node.
pub(super) fn open_table_row(
    builder: &mut ArenaBuilder<'_>,
    parent: MdNode,
    kind: Node,
    field: Field,
    start: SourcePos,
    end: SourcePos,
) {
    let trim_end = SourcePos(schemas::trim_trailing_newlines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut rec = arena::empty_record(kind, FieldCode::from(field), span);
    let mut raw_line = EMPTY_TEXT;
    if let Some(slice) = builder.source.0.get(start.0..trim_end.0) {
        raw_line = slice;
    }
    rec.numeric_value = NumericFact::Value(schemas::count_table_row_cells(raw_line));
    let node = builder.push_child(parent, rec);
    builder.push_frame(node, kind);
}

/// Handle `Event::End(tag_end)` and finalize accumulated text / cell counts on the closing frame.
pub(super) fn handle_end(builder: &mut ArenaBuilder<'_>, tag_end: TagEnd) {
    let Some(frame) = builder.storage.open_stack.pop() else {
        return;
    };
    if matches!(
        frame.kind,
        Node::FencedCodeBlock | Node::IndentedCodeBlock | Node::HtmlBlock | Node::FrontMatter
    ) {
        builder.verbatim = VerbatimMode::Normal;
    }
    let node_idx = schemas::u32_to_usize(frame.node.0);
    match frame.kind {
        Node::Heading => {
            let text = builder.intern(MdSlice(frame.plain_text.0.trim()));
            if let Some(rec) = builder.storage.nodes.get_mut(node_idx) {
                rec.static_name = text;
            }
        }
        Node::Link | Node::Image => {
            let text = builder.intern(MdSlice(&frame.plain_text.0));
            if let Some(rec) = builder.storage.nodes.get_mut(node_idx) {
                rec.decoded_text = text;
            }
        }
        Node::TableHead
        | Node::TableRow
        | Node::Document
        | Node::FrontMatter
        | Node::Paragraph
        | Node::Blockquote
        | Node::List
        | Node::ListItem
        | Node::FencedCodeBlock
        | Node::IndentedCodeBlock
        | Node::HtmlBlock
        | Node::ThematicBreak
        | Node::Table
        | Node::TableCell
        | Node::LinkDefinition
        | Node::FootnoteDefinition
        | Node::Emphasis
        | Node::Strong
        | Node::Strikethrough
        | Node::InlineCode
        | Node::InlineHtml
        | Node::Text
        | Node::SoftBreak
        | Node::HardBreak
        | Node::FootnoteReference
        | Node::TaskMarker => {}
    }
    debug_assert!(
        !matches!(tag_end, TagEnd::Paragraph) || frame.kind == Node::Paragraph,
        "balanced pulldown-cmark TagEnd"
    );
}

/// Handle `Event::Text`, coalescing contiguous text runs under the same parent (`CommonMark` text).
pub(super) fn handle_text(
    builder: &mut ArenaBuilder<'_>,
    text: MdSlice<'_>,
    start: SourcePos,
    end: SourcePos,
) {
    if builder.verbatim != VerbatimMode::Normal {
        return;
    }
    builder.accumulate_plain_text(text);
    let parent = builder.current_parent();
    let span = schemas::file_span(builder.bom, start, end);
    let parent_idx = schemas::u32_to_usize(parent.0);
    if let Some(NodeLink::Node(last_child)) = builder
        .storage
        .nodes
        .get(parent_idx)
        .map(|parent_rec| parent_rec.last_child)
    {
        let last_idx = schemas::u32_to_usize(last_child.0);
        if let Some(last_rec) = builder.storage.nodes.get_mut(last_idx)
            && last_rec.kind == Node::Text
            && last_rec.span.end == span.start
        {
            last_rec.span.end = span.end;
            if let TextRange::Present {
                start: text_start,
                end: text_end,
            } = last_rec.static_name
                && schemas::u32_to_usize(text_end.0) == builder.storage.text_buf.0.len()
            {
                builder.storage.text_buf.0.push_str(text.0);
                let new_end = schemas::checked_u32(builder.storage.text_buf.0.len());
                let merged = TextRange::Present {
                    start: text_start,
                    end: TextBytePos(new_end),
                };
                last_rec.static_name = merged;
                last_rec.decoded_text = merged;
            }
            return;
        }
    }
    let mut rec = arena::empty_record(Node::Text, FieldCode::NO_FIELD, span);
    let interned = builder.intern(text);
    rec.static_name = interned;
    rec.decoded_text = interned;
    builder.append_leaf(parent, rec);
}

/// Handle `Event::Code` (inline code span).
pub(super) fn handle_inline_code(
    builder: &mut ArenaBuilder<'_>,
    code: MdSlice<'_>,
    start: SourcePos,
    end: SourcePos,
) {
    builder.accumulate_plain_text(code);
    let parent = builder.current_parent();
    let span = schemas::file_span(builder.bom, start, end);
    let mut rec = arena::empty_record(Node::InlineCode, FieldCode::NO_FIELD, span);
    let interned = builder.intern(code);
    rec.static_name = interned;
    rec.decoded_text = interned;
    builder.append_leaf(parent, rec);
}

/// Handle `Event::InlineHtml`.
pub(super) fn handle_inline_html(
    builder: &mut ArenaBuilder<'_>,
    html: MdSlice<'_>,
    start: SourcePos,
    end: SourcePos,
) {
    let parent = builder.current_parent();
    let span = schemas::file_span(builder.bom, start, end);
    let mut rec = arena::empty_record(Node::InlineHtml, FieldCode::NO_FIELD, span);
    if let HtmlTagMatch::Element(tag_name) = schemas::opening_html_tag_name(html.0) {
        rec.static_name = builder.intern_ascii_lowercase(MdSlice(tag_name.0));
    }
    builder.append_leaf(parent, rec);
}

/// Handle `Event::Rule` (thematic break).
pub(super) fn handle_rule(builder: &mut ArenaBuilder<'_>, start: SourcePos, end: SourcePos) {
    let trim_end = SourcePos(schemas::trim_trailing_newlines(
        builder.source,
        start.0,
        end.0,
    ));
    let span = schemas::file_span(builder.bom, start, trim_end);
    let mut raw = EMPTY_TEXT;
    if let Some(slice) = builder.source.0.get(start.0..trim_end.0) {
        raw = slice.trim();
    }
    let mut rec = arena::empty_record(Node::ThematicBreak, FieldCode::NO_FIELD, span);
    rec.static_name = builder.intern(MdSlice(raw));
    builder.append_leaf(builder.current_parent(), rec);
}

/// Handle `Event::FootnoteReference`.
pub(super) fn handle_footnote_ref(
    builder: &mut ArenaBuilder<'_>,
    label: MdSlice<'_>,
    start: SourcePos,
    end: SourcePos,
) {
    let norm = schemas::normalize_label(label.0);
    let span = schemas::file_span(builder.bom, start, end);
    let mut rec = arena::empty_record(Node::FootnoteReference, FieldCode::NO_FIELD, span);
    rec.static_name = builder.intern(MdSlice(&norm.0));
    let count = builder
        .storage
        .footnote_ref_counts
        .entry(norm)
        .or_insert(RefCount(0_i64));
    count.0 += 1_i64;
    builder.append_leaf(builder.current_parent(), rec);
}

/// Handle simple leaf nodes (`SoftBreak`, `HardBreak`, `TaskMarker`).
pub(super) fn handle_leaf(
    builder: &mut ArenaBuilder<'_>,
    kind: Node,
    start: SourcePos,
    end: SourcePos,
    plain: MdSlice<'_>,
) {
    if !plain.0.is_empty() {
        builder.accumulate_plain_text(plain);
    }
    let span = schemas::file_span(builder.bom, start, end);
    builder.append_leaf(
        builder.current_parent(),
        arena::empty_record(kind, FieldCode::NO_FIELD, span),
    );
}
