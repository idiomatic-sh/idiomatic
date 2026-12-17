//! Lossless tree event driver for `pulldown_cmark`: emits nodes, tokens, and gap tokens
//! (whitespace, markup, and link-reference definitions) with parent-child field roles while
//! reusing per-worker buffers across files.

use super::constants::WHITE_SPACE;
use super::schemas;
use super::types::{Closing, Passed, Stretch, Within};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{Decodings, OpenSection, PendingCarry, WalkBuffers};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Field, Kind, Level};
use crate::domain::tokens::types::Token;
use pulldown_cmark::{Event, Tag, TagEnd};
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;

/// The offset of a byte index of the text.
pub(super) fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// Writes a lossless Markdown syntax tree into the tree writer using reused scratch buffers.
pub(super) struct NumberedWriter<'b, 'd, 's, Tree, V> {
    /// Selected operations for recording decoded tokens.
    view: &'d V,
    /// Target file tree writer.
    pub(super) builder: &'b mut Tree,
    /// Source file bytes for gap whitespace/markup classification.
    source: ByteSlice<'s>,
    /// Reused decoded token text store.
    decodings: &'d mut Decodings,
    /// Reused event-walk and gap-tokenizer buffers.
    walk: &'d mut WalkBuffers,
    /// Index of the next link-reference definition not yet passed.
    passed: Passed,
    /// Byte offset where the last emitted token ended.
    end: Offset,
}

impl<'b, 'd, 's, Tree: TreeRead, V: FileViewServicePort> NumberedWriter<'b, 'd, 's, Tree, V> {
    /// Opens a numbered writer whose document root node is already entered on `builder`.
    pub(super) fn new(
        view: &'d V,
        builder: &'b mut Tree,
        source: ByteSlice<'s>,
        decodings: &'d mut Decodings,
        walk: &'d mut WalkBuffers,
    ) -> Self {
        walk.numbered_open.clear();
        walk.numbered_open.push(Kind::Node(Node::Root));
        Self {
            view,
            builder,
            source,
            decodings,
            walk,
            passed: Passed(0),
            end: Offset::from(0_u32),
        }
    }

    /// Closes open sections according to `closing`, leaving each section node where its last block ended.
    fn close_sections(&mut self, closing: Closing) {
        while let Some(open) = self.walk.sections.last().copied() {
            let held = match closing {
                Closing::Heading {
                    depth: heading_depth,
                    level: heading_level,
                } => {
                    open.depth < heading_depth
                        || (open.depth == heading_depth && open.level < heading_level)
                }
                Closing::Within(open_depth) => open.depth < open_depth,
                Closing::Every => false,
            };
            if held {
                break;
            }
            let _: Option<OpenSection> = self.walk.sections.pop();
            self.leave();
        }
    }

    /// Opens the section of a heading `level` deep at `stretch.start`, closing shallower/equal sibling sections first.
    fn open_section(&mut self, level: Level, stretch: Stretch) {
        let depth = Count::from(self.walk.open.len());
        self.close_sections(Closing::Heading { depth, level });
        self.enter(Kind::Extra(Extra::Section), offset(stretch.start));
        self.walk.sections.push(OpenSection { level, depth });
    }

    /// Opens a construct node of `kind` at `stretch.start`.
    fn enter_construct(&mut self, kind: Kind, stretch: Stretch) {
        self.enter(kind, offset(stretch.start));
        self.walk.open.push(kind);
    }

    /// Closes the innermost open construct and any sections inside it.
    fn leave_construct(&mut self, stretch: Stretch) {
        let depth = Count::from(self.walk.open.len());
        self.close_sections(Closing::Within(depth));
        self.fill_to(offset(stretch.end));
        self.clear_pending();
        if self.walk.open.pop().is_some() {
            self.leave();
        }
    }

    /// Emits a leaf event token with optional decoded text.
    fn emit_event(
        &mut self,
        event: &Event<'_>,
        within: Within,
        stretch: Stretch,
        decoded: Option<NameText<'_>>,
    ) {
        if let Some(kind) = schemas::event_kind(event, within) {
            let start = offset(stretch.start);
            let end = offset(stretch.end);
            match decoded {
                Some(text) => self.decoded(kind, start, end, text),
                None => self.token(kind, start, end),
            }
        }
    }

    /// Dispatches one parser event into `writer`, updating `within` state.
    pub(super) fn handle_event(
        &mut self,
        within: &mut Within,
        event: &Event<'_>,
        stretch: Stretch,
    ) {
        match event {
            Event::Start(tag) => {
                match tag {
                    Tag::CodeBlock(_) => *within = Within::Code,
                    Tag::HtmlBlock => *within = Within::Indent,
                    Tag::Paragraph
                    | Tag::Heading { .. }
                    | Tag::BlockQuote(_)
                    | Tag::List(_)
                    | Tag::Item
                    | Tag::FootnoteDefinition(_)
                    | Tag::DefinitionList
                    | Tag::DefinitionListTitle
                    | Tag::DefinitionListDefinition
                    | Tag::Table(_)
                    | Tag::TableHead
                    | Tag::TableRow
                    | Tag::TableCell
                    | Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Superscript
                    | Tag::Subscript
                    | Tag::Link { .. }
                    | Tag::Image { .. }
                    | Tag::MetadataBlock(_) => {}
                }
                if let Tag::Heading { level, .. } = tag {
                    self.open_section(schemas::level_of(*level), stretch);
                }
                self.enter_construct(schemas::tag_kind(tag), stretch);
                if let Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } = tag {
                    self.set_pending(NameText::from(dest_url.as_ref()));
                } else if let Tag::FootnoteDefinition(label) = tag {
                    self.set_pending(NameText::from(label.as_ref()));
                } else if let Tag::Heading { level, .. } = tag {
                    self.set_pending(schemas::depth_of(*level));
                } else {
                    self.clear_pending();
                }
            }
            Event::End(end) => {
                if matches!(end, TagEnd::CodeBlock | TagEnd::HtmlBlock) {
                    *within = Within::Prose;
                }
                self.leave_construct(stretch);
            }
            Event::Text(text) => {
                let decoded = (*within == Within::Code).then_some(NameText::from(text.as_ref()));
                self.emit_event(event, *within, stretch, decoded);
            }
            Event::Code(code) => {
                self.emit_event(event, *within, stretch, Some(NameText::from(code.as_ref())));
            }
            Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::TaskListMarker(_) => self.emit_event(event, *within, stretch, None),
        }
    }

    /// Computes the field code for `kind` under the currently open parent node.
    fn field(&self, kind: Kind) -> FieldCode {
        let role = self
            .walk
            .numbered_open
            .last()
            .map_or(Field::None, |parent| Field::from((*parent, kind)));
        FieldCode::from(role)
    }

    /// Emits a plain token of `kind` over `from..to`.
    fn emit_token(&mut self, kind: Kind, from: Offset, to: Offset) {
        let field = self.field(kind);
        self.builder.token(types::kind_bits(kind), field, from, to);
    }

    /// Emits a token of `kind` over `from..to` and records its decoded text.
    fn emit_decoded(&mut self, kind: Kind, from: Offset, to: Offset, text: NameText<'_>) {
        let field = self.field(kind);
        self.builder.token(types::kind_bits(kind), field, from, to);
        self.view.record(self.decodings, from, to, text);
    }

    /// Emits a plain gap slice as whitespace or markup (attaching any pending carried text to the
    /// first non-whitespace markup token).
    fn emit_plain(&mut self, from: Offset, to: Offset) {
        let source: &[u8] = self.source.into();
        let bytes = source
            .get(
                usize::try_from(u32::from(from)).unwrap_or(usize::MAX)
                    ..usize::try_from(u32::from(to)).unwrap_or(usize::MAX),
            )
            .unwrap_or_default();
        if bytes.iter().all(|byte| WHITE_SPACE.contains(byte)) {
            self.emit_token(Kind::Token(Token::Whitespace), from, to);
        } else if self.walk.pending_state == PendingCarry::Carrying {
            self.walk.pending_state = PendingCarry::Empty;
            let field = self.field(Kind::Extra(Extra::Markup));
            self.builder.token(
                types::kind_bits(Kind::Extra(Extra::Markup)),
                field,
                from,
                to,
            );
            self.view.record(
                self.decodings,
                from,
                to,
                NameText::from(self.walk.pending_text.0.as_str()),
            );
        } else {
            self.emit_token(Kind::Extra(Extra::Markup), from, to);
        }
    }

    /// Writes the gap bytes from `from` to `to`, interleaving any link-reference definitions.
    fn fill_gap(&mut self, from: Offset, to: Offset) {
        let mut cursor = from;
        while cursor < to {
            while self
                .walk
                .definitions
                .get(self.passed.0)
                .is_some_and(|record| record.end <= cursor)
            {
                self.passed.0 += 1;
            }
            let next = self.walk.definitions.get(self.passed.0).copied();
            if let Some(record) = next.filter(|record| record.start <= cursor) {
                let stop = record.end.min(to);
                let field = self.field(Kind::Node(Node::Definition));
                self.builder.token(
                    types::kind_bits(Kind::Node(Node::Definition)),
                    field,
                    cursor,
                    stop,
                );
                let label = self
                    .walk
                    .definition_labels
                    .0
                    .get(usize::from(record.label.start)..usize::from(record.label.end))
                    .unwrap_or_default();
                self.view
                    .record(self.decodings, cursor, stop, NameText::from(label));
                cursor = stop;
            } else if let Some(start) = next.map(|record| record.start).filter(|&start| start < to)
            {
                self.emit_plain(cursor, start);
                cursor = start;
            } else {
                self.emit_plain(cursor, to);
                cursor = to;
            }
        }
    }

    /// Fills any uncovered gap bytes up to `to`.
    fn fill_to(&mut self, to: Offset) {
        if to > self.end {
            let from = self.end;
            self.fill_gap(from, to);
            self.end = to;
        }
    }

    /// Opens a node of `kind` at `start` after filling any preceding gap.
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.fill_to(start);
        let field = self.field(kind);
        self.builder
            .enter_node(types::kind_bits(kind), field, start.max(self.end));
        self.walk.numbered_open.push(kind);
    }

    /// Closes the innermost open node at the end of the last emitted token.
    fn leave(&mut self) {
        self.builder.leave_node(self.end);
        let _: Option<Kind> = self.walk.numbered_open.pop();
    }

    /// Emits a token of `kind` over `start..end` after filling any preceding gap.
    fn token(&mut self, kind: Kind, start: Offset, end: Offset) {
        self.fill_to(start);
        let clamped_start = start.max(self.end);
        let clamped_end = end.max(clamped_start);
        self.emit_token(kind, clamped_start, clamped_end);
        self.end = clamped_end;
    }

    /// Emits a decoded token of `kind` over `start..end` after filling any preceding gap.
    fn decoded(&mut self, kind: Kind, start: Offset, end: Offset, text: NameText<'_>) {
        self.fill_to(start);
        let clamped_start = start.max(self.end);
        let clamped_end = end.max(clamped_start);
        self.emit_decoded(kind, clamped_start, clamped_end, text);
        self.end = clamped_end;
    }

    /// Clears any pending carried text on construct exit.
    fn clear_pending(&mut self) {
        self.walk.pending_state = PendingCarry::Empty;
    }

    /// Sets the pending carried text to be attached to the next non-whitespace markup token.
    fn set_pending(&mut self, text: NameText<'_>) {
        self.walk.pending_text.0.clear();
        self.walk.pending_text.0.push_str(<&str>::from(text));
        self.walk.pending_state = PendingCarry::Carrying;
    }

    /// Finishes the document: fills the gap up to `read`, emits any invalid UTF-8 tail up to
    /// `length` as `Extra::Error`, and closes the document root node.
    pub(super) fn finish(&mut self, read: Count, length: Offset) {
        while !self.walk.open.is_empty() {
            self.leave_construct(Stretch {
                start: read,
                end: read,
            });
        }
        self.close_sections(Closing::Every);
        let read = offset(read);
        self.fill_to(read);
        if length > self.end {
            let from = self.end;
            self.emit_token(Kind::Extra(Extra::Error), from, length);
            self.end = length;
        }
        self.builder.leave_node(length);
        // The adapter drains open constructs and sections before finish, even on
        // invalid UTF-8. Only the root pushed in new can remain at this point.
        let root = self.walk.numbered_open.pop();
        debug_assert_eq!(
            root,
            Some(Kind::Node(Node::Root)),
            "the final construct must be the document root"
        );
        debug_assert_eq!(
            self.walk.numbered_open.len(),
            0,
            "all nested constructs must close before the root"
        );
    }
}
