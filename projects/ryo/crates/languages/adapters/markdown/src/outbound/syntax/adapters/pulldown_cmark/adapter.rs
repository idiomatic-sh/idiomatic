//! The syntax port, implemented with `pulldown-cmark`, the `CommonMark` pull parser: its events are written straight into the file
//! tree, with no intermediate document built. The parser gives a flat stream of events, each with the bytes it spans: a `Start` and an `End`
//! for each construct, and one event for each piece of text, code, HTML or break. The adapter opens a node for each construct and
//! writes a token for each other event; the bytes no event spans (the markers of blocks and spans, indentation, fences, link
//! destinations, the definitions of link references, blank lines) are tokens of their own, white space or markup, so the tokens
//! read back the whole file. A heading opens a section, a node the parser does not give, that holds it and the blocks after it up to
//! the next heading as deep or shallower among the same blocks, and ends where its last block ends. The code a code block holds and the code of a span are written with the text the library read from
//! them. The library's names stop here; what leaves is the language's own `Kind`.

use super::constants::{NOT_UTF8, OPTIONS, WHITE_SPACE};
use super::schemas;
use super::types::{Closing, MarkdownText, Passed, Stretch, Within, WriteCursor};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    Container, DefinitionRecord, Lexeme, OpenSection, ParserScratch, PendingCarry, TextSlice,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Field, Kind, Level};
use crate::domain::tokens::types::Token;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, Position, TokenDemand, TokenProjection, TokenText,
};

/// The offset of a byte index of the text.
fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// The `pulldown_cmark` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxPulldownCmarkAdapter<I, S, V> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Reads the valid UTF-8 source prefix.
    source: S,
    /// Decoded token writer bound by the provider.
    view: V,
}

impl<I, S, V> SyntaxPulldownCmarkAdapter<I, S, V> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, view: V, source: S) -> Self {
        Self {
            instruments,
            source,
            view,
        }
    }
}

impl<I: Instruments, S: Trees + Send + Sync + 'static, V: FileViewServicePort<Instruments = I>>
    SyntaxReadServicePort<I> for SyntaxPulldownCmarkAdapter<I, S, V>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxPulldownCmarkReader<'a, Tree, I, S, V>;
}

/// A single file's output and reusable event buffers, bound before parsing.
pub(super) struct SyntaxPulldownCmarkReader<'a, Tree, I, S, V> {
    /// Selected source and token services.
    parser: &'a SyntaxPulldownCmarkAdapter<I, S, V>,
    /// Output for this visit.
    builder: &'a mut Tree,
    /// Worker-owned parsing buffers.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree, I, S, V>
    From<(
        &'a SyntaxPulldownCmarkAdapter<I, S, V>,
        &'a mut Tree,
        &'a mut ParserScratch,
    )> for SyntaxPulldownCmarkReader<'a, Tree, I, S, V>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxPulldownCmarkAdapter<I, S, V>,
            &'a mut Tree,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            parser,
            builder,
            scratch,
        }
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    S: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> SyntaxPulldownCmarkReader<'_, Tree, I, S, V>
{
    /// Closes open sections according to `closing`, leaving each section node where its last block ended.
    fn close_sections(&mut self, cursor: &WriteCursor, closing: Closing) {
        while let Some(open) = self.scratch.walk.sections.last().copied() {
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
            let _: Option<OpenSection> = self.scratch.walk.sections.pop();
            self.leave(cursor);
        }
    }

    /// Opens the section of a heading `level` deep at `stretch.start`, closing shallower/equal sibling sections first.
    fn open_section(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        level: Level,
        stretch: Stretch,
    ) {
        let depth = Count::from(self.scratch.walk.open.len());
        self.close_sections(cursor, Closing::Heading { depth, level });
        self.enter(
            cursor,
            source,
            Kind::Extra(Extra::Section),
            offset(stretch.start),
        );
        self.scratch
            .walk
            .sections
            .push(OpenSection { level, depth });
    }

    /// Opens a construct node of `kind` at `stretch.start`.
    fn enter_construct(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        kind: Kind,
        stretch: Stretch,
    ) {
        self.enter(cursor, source, kind, offset(stretch.start));
        self.scratch.walk.open.push(kind);
    }

    /// Closes the innermost open construct and any sections inside it.
    fn leave_construct(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        stretch: Stretch,
    ) {
        let depth = Count::from(self.scratch.walk.open.len());
        self.close_sections(cursor, Closing::Within(depth));
        self.fill_to(cursor, source, offset(stretch.end));
        self.clear_pending();
        if self.scratch.walk.open.pop().is_some() {
            self.leave(cursor);
        }
    }

    /// Emits a leaf event token with optional decoded text.
    fn emit_event(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        event: &Event<'_>,
        within: Within,
        stretch: Stretch,
        decoded: Option<NameText<'_>>,
    ) {
        if let Some(kind) = schemas::event_kind(event, within) {
            let start = offset(stretch.start);
            let end = offset(stretch.end);
            match decoded {
                Some(text) => self.decoded(cursor, source, kind, start, end, text),
                None => self.token(cursor, source, kind, start, end),
            }
        }
    }

    /// Dispatches one parser event into this reader, updating `within` state.
    fn handle_event(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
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
                    self.open_section(cursor, source, schemas::level_of(*level), stretch);
                }
                self.enter_construct(cursor, source, schemas::tag_kind(tag), stretch);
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
                self.leave_construct(cursor, source, stretch);
            }
            Event::Text(text) => {
                let decoded = (*within == Within::Code).then_some(NameText::from(text.as_ref()));
                self.emit_event(cursor, source, event, *within, stretch, decoded);
            }
            Event::Code(code) => {
                self.emit_event(
                    cursor,
                    source,
                    event,
                    *within,
                    stretch,
                    Some(NameText::from(code.as_ref())),
                );
            }
            Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::TaskListMarker(_) => {
                self.emit_event(cursor, source, event, *within, stretch, None);
            }
        }
    }

    /// Computes the field code for `kind` under the currently open parent node.
    fn field(&self, kind: Kind) -> FieldCode {
        let role = self
            .scratch
            .walk
            .numbered_open
            .last()
            .map_or(Field::None, |parent| Field::from((parent.kind, kind)));
        FieldCode::from(role)
    }

    /// Advance the mixed sibling cursor when entering a child node.
    fn open_node(&mut self, kind: Kind, start: Offset) {
        let field = self.field(kind);
        let id = Position::from(u32::try_from(self.builder.kind_codes().len()).unwrap_or(u32::MAX));
        if let Some(parent) = self.scratch.walk.numbered_open.last_mut() {
            parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
        }
        self.builder
            .enter_node(types::kind_bits(kind), field, start);
        self.scratch.walk.numbered_open.push(Container {
            kind,
            id,
            next: ChildOrdinal::from(0),
        });
    }

    /// Retain only the requested parser leaves. Node events go directly to the writer.
    fn lexeme(&mut self, kind: Kind, end: Offset) {
        if self.builder.token_demand() == TokenDemand::WithTokens
            && let Some(parent) = self.scratch.walk.numbered_open.last_mut()
        {
            self.scratch.walk.lexemes.push(Lexeme {
                parent: parent.id,
                ordinal: parent.next,
                container: parent.kind,
                kind,
                end,
            });
            parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
        }
    }
    /// Emits a plain gap slice as whitespace or markup (attaching any pending carried text to the
    /// first non-whitespace markup token).
    fn emit_plain(&mut self, source: ByteSlice<'_>, from: Offset, to: Offset) {
        let source_bytes: &[u8] = source.into();
        let bytes = source_bytes
            .get(
                usize::try_from(u32::from(from)).unwrap_or(usize::MAX)
                    ..usize::try_from(u32::from(to)).unwrap_or(usize::MAX),
            )
            .unwrap_or_default();
        if bytes.iter().all(|byte| WHITE_SPACE.contains(byte)) {
            self.lexeme(Kind::Token(Token::Whitespace), to);
        } else if self.scratch.walk.pending_state == PendingCarry::Carrying {
            self.scratch.walk.pending_state = PendingCarry::Empty;
            self.lexeme(Kind::Extra(Extra::Markup), to);
            self.parser.view.record(
                &mut self.scratch.decodings,
                from,
                to,
                NameText::from(self.scratch.walk.pending_text.0.as_str()),
            );
        } else {
            self.lexeme(Kind::Extra(Extra::Markup), to);
        }
    }

    /// Writes the gap bytes from `from` to `to`, interleaving any link-reference definitions.
    fn fill_gap(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        from: Offset,
        to: Offset,
    ) {
        let mut position = from;
        while position < to {
            while self
                .scratch
                .walk
                .definitions
                .get(cursor.passed.0)
                .is_some_and(|record| record.end <= position)
            {
                cursor.passed.0 += 1;
            }
            let next = self.scratch.walk.definitions.get(cursor.passed.0).copied();
            if let Some(record) = next.filter(|record| record.start <= position) {
                let stop = record.end.min(to);
                self.lexeme(Kind::Node(Node::Definition), stop);
                let label = self
                    .scratch
                    .walk
                    .definition_labels
                    .0
                    .get(usize::from(record.label.start)..usize::from(record.label.end))
                    .unwrap_or_default();
                self.parser.view.record(
                    &mut self.scratch.decodings,
                    position,
                    stop,
                    NameText::from(label),
                );
                position = stop;
            } else if let Some(start) = next.map(|record| record.start).filter(|&start| start < to)
            {
                self.emit_plain(source, position, start);
                position = start;
            } else {
                self.emit_plain(source, position, to);
                position = to;
            }
        }
    }

    /// Fills any uncovered gap bytes up to `to`.
    fn fill_to(&mut self, cursor: &mut WriteCursor, source: ByteSlice<'_>, to: Offset) {
        if to > cursor.end {
            let from = cursor.end;
            if self.builder.token_demand() == TokenDemand::WithTokens {
                self.fill_gap(cursor, source, from, to);
            }
            cursor.end = to;
        }
    }

    /// Opens a node of `kind` at `start` after filling any preceding gap.
    fn enter(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        kind: Kind,
        start: Offset,
    ) {
        self.fill_to(cursor, source, start);
        self.open_node(kind, start.max(cursor.end));
    }

    /// Closes the innermost open node at the end of the last emitted token.
    fn leave(&mut self, cursor: &WriteCursor) {
        self.builder.leave_node(cursor.end);
        let _: Option<Container> = self.scratch.walk.numbered_open.pop();
    }

    /// Emits a token of `kind` over `start..end` after filling any preceding gap.
    fn token(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        kind: Kind,
        start: Offset,
        end: Offset,
    ) {
        self.fill_to(cursor, source, start);
        let clamped_start = start.max(cursor.end);
        let clamped_end = end.max(clamped_start);
        self.lexeme(kind, clamped_end);
        cursor.end = clamped_end;
    }

    /// Emits a decoded token of `kind` over `start..end` after filling any preceding gap.
    fn decoded(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        kind: Kind,
        start: Offset,
        end: Offset,
        text: NameText<'_>,
    ) {
        self.fill_to(cursor, source, start);
        let clamped_start = start.max(cursor.end);
        let clamped_end = end.max(clamped_start);
        self.lexeme(kind, clamped_end);
        if self.builder.token_demand() == TokenDemand::WithTokens {
            self.parser.view.record(
                &mut self.scratch.decodings,
                clamped_start,
                clamped_end,
                text,
            );
        }
        cursor.end = clamped_end;
    }

    /// Clears any pending carried text on construct exit.
    fn clear_pending(&mut self) {
        self.scratch.walk.pending_state = PendingCarry::Empty;
    }

    /// Sets the pending carried text to be attached to the next non-whitespace markup token.
    fn set_pending(&mut self, text: NameText<'_>) {
        if self.builder.token_demand() == TokenDemand::NodesOnly {
            return;
        }
        self.scratch.walk.pending_text.0.clear();
        self.scratch
            .walk
            .pending_text
            .0
            .push_str(<&str>::from(text));
        self.scratch.walk.pending_state = PendingCarry::Carrying;
    }

    /// Finishes the document: fills the gap up to `read`, emits any invalid UTF-8 tail up to
    /// `length` as `Extra::Error`, and closes the document root node.
    fn finish(
        &mut self,
        cursor: &mut WriteCursor,
        source: ByteSlice<'_>,
        read: Count,
        length: Offset,
    ) {
        while !self.scratch.walk.open.is_empty() {
            self.leave_construct(
                cursor,
                source,
                Stretch {
                    start: read,
                    end: read,
                },
            );
        }
        self.close_sections(cursor, Closing::Every);
        let read = offset(read);
        self.fill_to(cursor, source, read);
        if length > cursor.end {
            self.lexeme(Kind::Extra(Extra::Error), length);
            cursor.end = length;
        }
        self.builder.leave_node(length);
        // The adapter drains open constructs and sections before finish, even on
        // invalid UTF-8. Only the root pushed at the start of read can remain at this point.
        let root = self.scratch.walk.numbered_open.pop();
        debug_assert_eq!(
            root.map(|parent| parent.kind),
            Some(Kind::Node(Node::Root)),
            "the final construct must be the document root"
        );
        debug_assert_eq!(
            self.scratch.walk.numbered_open.len(),
            0,
            "all nested constructs must close before the root"
        );
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    S: Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> BoundSyntaxServicePort for SyntaxPulldownCmarkReader<'_, Tree, I, S, V>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let demand = self.builder.token_demand();
        self.builder.defer_tokens();
        self.scratch.walk.lexemes.clear();
        self.scratch.walk.numbered_open.clear();
        self.scratch.decodings.places.clear();
        self.scratch.decodings.text.0.clear();
        let bytes: &[u8] = request.source.into();
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxPulldownCmarkAdapter.read)
        )));
        let content = MarkdownText(<&str>::from(
            self.parser.source.readable_text(request.source).0,
        ));
        self.open_node(Kind::Node(Node::Root), Offset::from(0_u32));
        let parser = Parser::new_ext(content.0, OPTIONS);
        self.scratch.walk.definitions.clear();
        self.scratch.walk.definition_labels.0.clear();
        if demand == TokenDemand::WithTokens {
            for (label, definition) in parser.reference_definitions().iter() {
                let label_start = self.scratch.walk.definition_labels.0.len();
                self.scratch.walk.definition_labels.0.push_str(label);
                let label_end = self.scratch.walk.definition_labels.0.len();
                self.scratch.walk.definitions.push(DefinitionRecord {
                    start: offset(Count::from(definition.span.start)),
                    end: offset(Count::from(definition.span.end)),
                    label: TextSlice {
                        start: Count::from(label_start),
                        end: Count::from(label_end),
                    },
                });
            }
            self.scratch
                .walk
                .definitions
                .sort_unstable_by_key(|record| record.start);
        }
        self.scratch.walk.open.clear();
        self.scratch.walk.sections.clear();
        self.scratch.walk.pending_state = PendingCarry::Empty;

        let mut cursor = WriteCursor {
            passed: Passed(0),
            end: Offset::from(0_u32),
        };
        let mut within = Within::Prose;
        for (each, range) in parser.into_offset_iter() {
            let stretch = Stretch {
                start: Count::from(range.start),
                end: Count::from(range.end),
            };
            self.handle_event(&mut cursor, request.source, &mut within, &each, stretch);
        }
        let read = Count::from(content.0.len());
        self.finish(
            &mut cursor,
            request.source,
            read,
            offset(Count::from(bytes.len())),
        );

        if demand == TokenDemand::WithTokens {
            let mut start = Offset::from(0_u32);
            let tokens = self.scratch.walk.lexemes.drain(..).map(|leaf| {
                let span = ByteSpan {
                    start,
                    end: leaf.end,
                };
                start = leaf.end;
                TokenProjection {
                    parent: leaf.parent,
                    ordinal: leaf.ordinal,
                    kind: types::kind_bits(leaf.kind),
                    field: FieldCode::from(Field::from((leaf.container, leaf.kind))),
                    span,
                    text: TokenText::AsWritten,
                }
            });
            let _mixed = self.builder.materialize_tokens(tokens);
        }
        let accepted = content.0.len() == bytes.len();
        if !accepted {
            self.builder.diagnose(
                offset(read),
                offset(Count::from(bytes.len())),
                NameText::from(NOT_UTF8),
            );
        }
        self.builder.set_syntax_acceptance(if accepted {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}
