//! Single-pass `pulldown-cmark` AST and lexical-token arena construction in `MdStorage`.

use super::super::constants::{SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES};
use super::super::schemas;
use super::super::types::{
    HtmlTagMatch, MdNode, MdNodeRecord, MdSource, MdStorage, NodeLink, NumericFact, OpenFrame,
    PendingLinkDef, ReadCount, SourceLen, SourcePos, TextBytePos, TextRange, VerbatimMode,
    VerbatimSpan,
};
use super::blocks::{self, LinkOpen, ListStart};
use super::finish;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeOperator};
use ryo_language::{ByteSpan, FieldCode, Offset};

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
        storage.link_def_steps = 0_usize;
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
            Event::Start(tag) => builder.handle_start(tag, start, end),
            Event::End(tag_end) => builder.handle_end(tag_end),
            Event::Text(text) => builder.handle_text(text.as_ref(), start, end),
            Event::Code(code) => builder.handle_inline_code(code.as_ref(), start, end),
            Event::Html(html) => {
                if builder.verbatim != VerbatimMode::HtmlBlock {
                    builder.handle_inline_html(html.as_ref(), start, end);
                }
            }
            Event::InlineHtml(html) => builder.handle_inline_html(html.as_ref(), start, end),
            Event::SoftBreak => builder.handle_leaf(Node::SoftBreak, start, end, " "),
            Event::HardBreak => builder.handle_leaf(Node::HardBreak, start, end, "\n"),
            Event::Rule => builder.handle_rule(start, end),
            Event::FootnoteReference(label) => {
                builder.handle_footnote_ref(label.as_ref(), start, end);
            }
            Event::TaskListMarker(_) => builder.handle_leaf(Node::TaskMarker, start, end, ""),
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                builder.handle_text(text.as_ref(), start, end);
            }
        }
    }

    for (label, def) in iter.reference_definitions().iter() {
        let dest = builder.intern(def.dest.as_ref());
        builder.storage.link_defs.push(PendingLinkDef {
            label: schemas::normalize_label(label),
            dest,
            start: SourcePos(def.span.start),
            end: SourcePos(def.span.end),
        });
    }

    finish::finish_document(builder)
}

/// Stateful arena builder consuming `pulldown-cmark` `(Event, Range<usize>)` pairs in one pass.
pub(super) struct ArenaBuilder<'a> {
    /// Reusable worker arena.
    pub(super) storage: &'a mut MdStorage,
    /// Borrowed UTF-8 Markdown source after optional BOM.
    pub(super) source: MdSource<'a>,
    /// Leading BOM byte shift.
    pub(super) bom: Offset,
    /// Current verbatim-leaf nesting state.
    pub(super) verbatim: VerbatimMode,
}

impl ArenaBuilder<'_> {
    /// Initialize root `Document` node at index `0`.
    fn prepare_root(&mut self, full_len: SourceLen) {
        let root_span = ByteSpan {
            start: Offset::from(0_u32),
            end: full_len.0,
        };
        let root = MdNode(0_u32);
        self.storage
            .nodes
            .push(empty_record(Node::Document, FieldCode::NO_FIELD, root_span));
        self.storage.open_stack.push(OpenFrame {
            node: root,
            kind: Node::Document,
            plain_text: String::new(),
        });
    }

    /// Intern `text` into `storage.text_buf` and return its compact `TextRange`.
    pub(super) fn intern(&mut self, text: &str) -> TextRange {
        let start = schemas::checked_u32(self.storage.text_buf.0.len());
        self.storage.text_buf.0.push_str(text);
        let end = schemas::checked_u32(self.storage.text_buf.0.len());
        TextRange::Present {
            start: TextBytePos(start),
            end: TextBytePos(end),
        }
    }

    /// Intern `text` ASCII-lowercased in place into `storage.text_buf` without temporary allocation.
    fn intern_ascii_lowercase(&mut self, text: &str) -> TextRange {
        let start_usize = self.storage.text_buf.0.len();
        let start = schemas::checked_u32(start_usize);
        self.storage.text_buf.0.push_str(text);
        if let Some(appended) = self.storage.text_buf.0.get_mut(start_usize..) {
            appended.make_ascii_lowercase();
        }
        let end = schemas::checked_u32(self.storage.text_buf.0.len());
        TextRange::Present {
            start: TextBytePos(start),
            end: TextBytePos(end),
        }
    }

    /// Append a new `MdNodeRecord` as the last child of `parent` and return its handle.
    pub(super) fn push_child(&mut self, parent: MdNode, record: MdNodeRecord) -> MdNode {
        let idx = schemas::checked_u32(self.storage.nodes.len());
        let child = MdNode(idx);
        let mut rec = record;
        let parent_idx = usize::try_from(parent.0).unwrap_or(usize::MAX);
        let prev = self
            .storage
            .nodes
            .get(parent_idx)
            .map_or(NodeLink::None, |parent_rec| parent_rec.last_child);
        rec.prev_sibling = prev;
        self.storage.nodes.push(rec);

        if let NodeLink::Node(prev_node) = prev
            && let Some(prev_rec) = self
                .storage
                .nodes
                .get_mut(usize::try_from(prev_node.0).unwrap_or(usize::MAX))
        {
            prev_rec.next_sibling = NodeLink::Node(child);
        }
        if let Some(parent_rec) = self.storage.nodes.get_mut(parent_idx) {
            if parent_rec.first_child == NodeLink::None {
                parent_rec.first_child = NodeLink::Node(child);
            }
            parent_rec.last_child = NodeLink::Node(child);
        }
        child
    }

    /// Append a leaf child node without returning its handle.
    fn append_leaf(&mut self, parent: MdNode, record: MdNodeRecord) {
        let node = self.push_child(parent, record);
        debug_assert!(
            usize::try_from(node.0).is_ok_and(|idx| idx < self.storage.nodes.len()),
            "appended leaf handle must be in bounds"
        );
    }

    /// Push a container frame onto `open_stack`.
    pub(super) fn push_frame(&mut self, node: MdNode, kind: Node) {
        self.storage.open_stack.push(OpenFrame {
            node,
            kind,
            plain_text: String::new(),
        });
    }

    /// Current top open container node on `open_stack`.
    fn current_parent(&self) -> MdNode {
        self.storage
            .open_stack
            .last()
            .map_or(MdNode(0_u32), |frame| frame.node)
    }

    /// Append plain text into all enclosing frames that accumulate text (`Heading`, `Link`, `Image`).
    fn accumulate_plain_text(&mut self, piece: &str) {
        for frame in self.storage.open_stack.iter_mut().rev() {
            if matches!(frame.kind, Node::Heading | Node::Link | Node::Image) {
                frame.plain_text.push_str(piece);
            }
        }
    }

    /// Handle `Event::Start(tag)` by delegating to block and inline opening helpers.
    fn handle_start(&mut self, tag: Tag<'_>, start: SourcePos, end: SourcePos) {
        let parent = self.current_parent();
        match tag {
            Tag::Paragraph => self.open_simple_block(parent, Node::Paragraph, start, end),
            Tag::Heading { level, .. } => {
                blocks::open_heading(self, parent, schemas::heading_level_num(level), start, end);
            }
            Tag::BlockQuote(_) => self.open_blockquote(parent, start, end),
            Tag::CodeBlock(kind) => blocks::open_code_block(self, parent, kind, start, end),
            Tag::HtmlBlock => self.open_html_block(parent, start, end),
            Tag::MetadataBlock(_) => self.open_front_matter(parent, start, end),
            Tag::List(ordered_start) => {
                let start_kind = match ordered_start {
                    Some(num) => ListStart::Ordered(num),
                    None => ListStart::Unordered,
                };
                blocks::open_list(self, parent, start_kind, start, end);
            }
            Tag::Item => blocks::open_list_item(self, parent, start, end),
            Tag::FootnoteDefinition(label) => {
                self.open_footnote_definition(parent, label.as_ref(), start, end);
            }
            Tag::Table(alignments) => self.open_table(parent, alignments.len(), start, end),
            Tag::TableHead => {
                self.open_table_row(parent, Node::TableHead, Field::Header, start, end);
            }
            Tag::TableRow => self.open_table_row(parent, Node::TableRow, Field::Row, start, end),
            Tag::TableCell => self.open_table_cell(parent, start, end),
            Tag::Emphasis => blocks::open_delimited_inline(
                self,
                parent,
                Node::Emphasis,
                crate::domain::tokens::types::Token::EmphasisDelim,
                1_usize,
                start,
                end,
            ),
            Tag::Strong => blocks::open_delimited_inline(
                self,
                parent,
                Node::Strong,
                crate::domain::tokens::types::Token::StrongDelim,
                2_usize,
                start,
                end,
            ),
            Tag::Strikethrough => self.open_simple_inline(parent, Node::Strikethrough, start, end),
            Tag::Link {
                link_type,
                dest_url,
                id,
                ..
            } => blocks::open_link_or_image(
                self,
                parent,
                LinkOpen {
                    kind: Node::Link,
                    link_type,
                    dest_url: dest_url.as_ref(),
                    id: id.as_ref(),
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
                self,
                parent,
                LinkOpen {
                    kind: Node::Image,
                    link_type,
                    dest_url: dest_url.as_ref(),
                    id: id.as_ref(),
                    start,
                    end,
                },
            ),
            Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript => self.open_simple_inline(parent, Node::Paragraph, start, end),
        }
    }

    /// Open a simple block container whose span trims trailing blank lines.
    fn open_simple_block(&mut self, parent: MdNode, kind: Node, start: SourcePos, end: SourcePos) {
        let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
            self.source,
            start.0,
            end.0,
        ));
        let span = schemas::file_span(self.bom, start, trim_end);
        let node = self.push_child(parent, empty_record(kind, FieldCode::NO_FIELD, span));
        self.push_frame(node, kind);
    }

    /// Open a simple inline container preserving its exact source span.
    fn open_simple_inline(&mut self, parent: MdNode, kind: Node, start: SourcePos, end: SourcePos) {
        let span = schemas::file_span(self.bom, start, end);
        let node = self.push_child(parent, empty_record(kind, FieldCode::NO_FIELD, span));
        self.push_frame(node, kind);
    }

    /// Open a `Blockquote` container node.
    fn open_blockquote(&mut self, parent: MdNode, start: SourcePos, end: SourcePos) {
        let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
            self.source,
            start.0,
            end.0,
        ));
        let span = schemas::file_span(self.bom, start, trim_end);
        let node = self.push_child(
            parent,
            empty_record(Node::Blockquote, FieldCode::NO_FIELD, span),
        );
        self.push_frame(node, Node::Blockquote);
    }

    /// Open a `FootnoteDefinition` container node.
    fn open_footnote_definition(
        &mut self,
        parent: MdNode,
        label: &str,
        start: SourcePos,
        end: SourcePos,
    ) {
        let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
            self.source,
            start.0,
            end.0,
        ));
        let span = schemas::file_span(self.bom, start, trim_end);
        let mut rec = empty_record(Node::FootnoteDefinition, FieldCode::NO_FIELD, span);
        let norm = schemas::normalize_label(label);
        rec.static_name = self.intern(&norm);
        rec.binding_reads = ReadCount::Count(0_i64);
        let node = self.push_child(parent, rec);
        self.push_frame(node, Node::FootnoteDefinition);
    }

    /// Open a GFM `Table` container node with its column count.
    fn open_table(&mut self, parent: MdNode, columns: usize, start: SourcePos, end: SourcePos) {
        let trim_end = SourcePos(schemas::trim_trailing_blank_lines(
            self.source,
            start.0,
            end.0,
        ));
        let span = schemas::file_span(self.bom, start, trim_end);
        let mut rec = empty_record(Node::Table, FieldCode::NO_FIELD, span);
        rec.numeric_value = NumericFact::Value(i64::try_from(columns).unwrap_or(0_i64));
        let node = self.push_child(parent, rec);
        self.push_frame(node, Node::Table);
    }

    /// Open a `TableCell` container node.
    fn open_table_cell(&mut self, parent: MdNode, start: SourcePos, end: SourcePos) {
        let span = schemas::file_span(self.bom, start, end);
        let node = self.push_child(
            parent,
            empty_record(Node::TableCell, FieldCode::from(Field::Cell), span),
        );
        self.push_frame(node, Node::TableCell);
    }

    /// Open a raw `HtmlBlock` leaf node.
    fn open_html_block(&mut self, parent: MdNode, start: SourcePos, end: SourcePos) {
        let trim_end = SourcePos(schemas::trim_trailing_newlines(self.source, start.0, end.0));
        let span = schemas::file_span(self.bom, start, trim_end);
        let mut rec = empty_record(Node::HtmlBlock, FieldCode::NO_FIELD, span);
        if let Some(raw) = self.source.0.get(start.0..trim_end.0)
            && let HtmlTagMatch::Element(tag_name) = schemas::opening_html_tag_name(raw)
        {
            let start_usize = self.storage.text_buf.0.len();
            let buf_start = schemas::checked_u32(start_usize);
            self.storage.text_buf.0.push_str(tag_name);
            if let Some(appended) = self.storage.text_buf.0.get_mut(start_usize..) {
                appended.make_ascii_lowercase();
            }
            let buf_end = schemas::checked_u32(self.storage.text_buf.0.len());
            rec.static_name = TextRange::Present {
                start: TextBytePos(buf_start),
                end: TextBytePos(buf_end),
            };
        }
        let node = self.push_child(parent, rec);
        self.storage
            .verbatim_spans
            .push(VerbatimSpan { start, end });
        self.verbatim = VerbatimMode::HtmlBlock;
        self.push_frame(node, Node::HtmlBlock);
    }

    /// Open a YAML `FrontMatter` leaf node.
    fn open_front_matter(&mut self, parent: MdNode, start: SourcePos, end: SourcePos) {
        let trim_end = SourcePos(schemas::trim_trailing_newlines(self.source, start.0, end.0));
        let span = schemas::file_span(self.bom, start, trim_end);
        let mut rec = empty_record(Node::FrontMatter, FieldCode::NO_FIELD, span);
        let mut raw = "";
        if let Some(slice) = self.source.0.get(start.0..trim_end.0) {
            raw = slice;
        }
        rec.static_name = self.intern(raw);
        let node = self.push_child(parent, rec);
        self.storage
            .verbatim_spans
            .push(VerbatimSpan { start, end });
        self.verbatim = VerbatimMode::FrontMatter;
        self.push_frame(node, Node::FrontMatter);
    }

    /// Open a `TableHead` or `TableRow` container node.
    fn open_table_row(
        &mut self,
        parent: MdNode,
        kind: Node,
        field: Field,
        start: SourcePos,
        end: SourcePos,
    ) {
        let trim_end = SourcePos(schemas::trim_trailing_newlines(self.source, start.0, end.0));
        let span = schemas::file_span(self.bom, start, trim_end);
        let mut rec = empty_record(kind, FieldCode::from(field), span);
        let mut raw_line = "";
        if let Some(slice) = self.source.0.get(start.0..trim_end.0) {
            raw_line = slice;
        }
        rec.numeric_value = NumericFact::Value(schemas::count_table_row_cells(raw_line));
        let node = self.push_child(parent, rec);
        self.push_frame(node, kind);
    }

    /// Handle `Event::End(tag_end)` and finalize accumulated text / cell counts on the closing frame.
    fn handle_end(&mut self, tag_end: TagEnd) {
        let Some(frame) = self.storage.open_stack.pop() else {
            return;
        };
        if matches!(
            frame.kind,
            Node::FencedCodeBlock | Node::IndentedCodeBlock | Node::HtmlBlock | Node::FrontMatter
        ) {
            self.verbatim = VerbatimMode::Normal;
        }
        let node_idx = usize::try_from(frame.node.0).unwrap_or(usize::MAX);
        match frame.kind {
            Node::Heading => {
                let text = self.intern(frame.plain_text.trim());
                if let Some(rec) = self.storage.nodes.get_mut(node_idx) {
                    rec.static_name = text;
                }
            }
            Node::Link | Node::Image => {
                let text = self.intern(&frame.plain_text);
                if let Some(rec) = self.storage.nodes.get_mut(node_idx) {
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
    fn handle_text(&mut self, text: &str, start: SourcePos, end: SourcePos) {
        if self.verbatim != VerbatimMode::Normal {
            return;
        }
        self.accumulate_plain_text(text);
        let parent = self.current_parent();
        let span = schemas::file_span(self.bom, start, end);
        let parent_idx = usize::try_from(parent.0).unwrap_or(usize::MAX);
        if let Some(NodeLink::Node(last_child)) = self
            .storage
            .nodes
            .get(parent_idx)
            .map(|parent_rec| parent_rec.last_child)
        {
            let last_idx = usize::try_from(last_child.0).unwrap_or(usize::MAX);
            if let Some(last_rec) = self.storage.nodes.get_mut(last_idx)
                && last_rec.kind == Node::Text
                && last_rec.span.end == span.start
            {
                last_rec.span.end = span.end;
                if let TextRange::Present {
                    start: text_start,
                    end: text_end,
                } = last_rec.static_name
                    && usize::try_from(text_end.0).unwrap_or(usize::MAX)
                        == self.storage.text_buf.0.len()
                {
                    self.storage.text_buf.0.push_str(text);
                    let new_end = schemas::checked_u32(self.storage.text_buf.0.len());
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
        let mut rec = empty_record(Node::Text, FieldCode::NO_FIELD, span);
        let interned = self.intern(text);
        rec.static_name = interned;
        rec.decoded_text = interned;
        self.append_leaf(parent, rec);
    }

    /// Handle `Event::Code` (inline code span).
    fn handle_inline_code(&mut self, code: &str, start: SourcePos, end: SourcePos) {
        self.accumulate_plain_text(code);
        let parent = self.current_parent();
        let span = schemas::file_span(self.bom, start, end);
        let mut rec = empty_record(Node::InlineCode, FieldCode::NO_FIELD, span);
        let interned = self.intern(code);
        rec.static_name = interned;
        rec.decoded_text = interned;
        self.append_leaf(parent, rec);
    }

    /// Handle `Event::InlineHtml`.
    fn handle_inline_html(&mut self, html: &str, start: SourcePos, end: SourcePos) {
        let parent = self.current_parent();
        let span = schemas::file_span(self.bom, start, end);
        let mut rec = empty_record(Node::InlineHtml, FieldCode::NO_FIELD, span);
        if let HtmlTagMatch::Element(tag_name) = schemas::opening_html_tag_name(html) {
            rec.static_name = self.intern_ascii_lowercase(tag_name);
        }
        self.append_leaf(parent, rec);
    }

    /// Handle `Event::Rule` (thematic break).
    fn handle_rule(&mut self, start: SourcePos, end: SourcePos) {
        let trim_end = SourcePos(schemas::trim_trailing_newlines(self.source, start.0, end.0));
        let span = schemas::file_span(self.bom, start, trim_end);
        let mut raw = "";
        if let Some(slice) = self.source.0.get(start.0..trim_end.0) {
            raw = slice.trim();
        }
        let mut rec = empty_record(Node::ThematicBreak, FieldCode::NO_FIELD, span);
        rec.static_name = self.intern(raw);
        self.append_leaf(self.current_parent(), rec);
    }

    /// Handle `Event::FootnoteReference`.
    fn handle_footnote_ref(&mut self, label: &str, start: SourcePos, end: SourcePos) {
        let norm = schemas::normalize_label(label);
        *self
            .storage
            .footnote_ref_counts
            .entry(norm.clone())
            .or_insert(0_i64) += 1_i64;
        let span = schemas::file_span(self.bom, start, end);
        let mut rec = empty_record(Node::FootnoteReference, FieldCode::NO_FIELD, span);
        rec.static_name = self.intern(&norm);
        self.append_leaf(self.current_parent(), rec);
    }

    /// Handle simple leaf nodes (`SoftBreak`, `HardBreak`, `TaskMarker`).
    fn handle_leaf(&mut self, kind: Node, start: SourcePos, end: SourcePos, plain: &str) {
        if !plain.is_empty() {
            self.accumulate_plain_text(plain);
        }
        let span = schemas::file_span(self.bom, start, end);
        self.append_leaf(
            self.current_parent(),
            empty_record(kind, FieldCode::NO_FIELD, span),
        );
    }
}

/// Construct a default `MdNodeRecord` with no children, tokens, or optional facts.
#[inline]
pub(super) const fn empty_record(kind: Node, field: FieldCode, span: ByteSpan) -> MdNodeRecord {
    MdNodeRecord {
        kind,
        field,
        span,
        operator: NodeOperator::Absent,
        static_name: TextRange::Absent,
        decoded_text: TextRange::Absent,
        qualified_name: TextRange::Absent,
        numeric_value: NumericFact::Absent,
        binding_reads: ReadCount::Absent,
        first_child: NodeLink::None,
        last_child: NodeLink::None,
        prev_sibling: NodeLink::None,
        next_sibling: NodeLink::None,
    }
}
