//! The syntax port, implemented with `pulldown-cmark`, the `CommonMark` pull parser: its events are written straight into the file
//! tree, with no intermediate document built. The parser gives a flat stream of events, each with the bytes it spans: a `Start` and an `End`
//! for each construct, and one event for each piece of text, code, HTML or break. The adapter opens a node for each construct and
//! writes a token for each other event; the bytes no event spans (the markers of blocks and spans, indentation, fences, link
//! destinations, the definitions of link references, blank lines) are tokens of their own, white space or markup, so the tokens
//! read back the whole file. A heading opens a section, a node the parser does not give, that holds it and the blocks after it up to
//! the next heading as deep or shallower among the same blocks, and ends where its last block ends. The code a code block holds and the code of a span are written with the text the library read from
//! them. The library's names stop here; what leaves is the language's own `Kind`.

use super::constants::{NOT_UTF8, OPTIONS};
use super::schemas::{depth_of, event_kind, level_of, tag_kind};
use super::types::{Closing, MarkdownText, Stretch, Within};
use super::writer::NumberedWriter;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::file_view::types::{DefinitionRecord, OpenSection, PendingCarry, TextSlice};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind, Level};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{Count, NameText, Offset, SyntaxAcceptance};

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

/// The offset of a byte index of the text.
fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// Closes open sections according to `closing`, leaving each section node where its last block ended.
fn close_sections<I>(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        impl ryo_language::TreeRead,
        impl FileViewServicePort<Instruments = I>,
    >,
    closing: Closing,
) where
    I: ryo_language::Instruments,
{
    while let Some(open) = writer.walk.sections.last().copied() {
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
        let _: Option<OpenSection> = writer.walk.sections.pop();
        writer.leave();
    }
}

/// Opens the section of a heading `level` deep at `stretch.start`, closing shallower/equal sibling sections first.
fn open_section<I>(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        impl ryo_language::TreeRead,
        impl FileViewServicePort<Instruments = I>,
    >,
    level: Level,
    stretch: Stretch,
) where
    I: ryo_language::Instruments,
{
    let depth = Count::from(writer.walk.open.len());
    close_sections(writer, Closing::Heading { depth, level });
    writer.enter(Kind::Extra(Extra::Section), offset(stretch.start));
    writer.walk.sections.push(OpenSection { level, depth });
}

/// Opens a construct node of `kind` at `stretch.start`.
fn enter_construct<I>(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        impl ryo_language::TreeRead,
        impl FileViewServicePort<Instruments = I>,
    >,
    kind: Kind,
    stretch: Stretch,
) where
    I: ryo_language::Instruments,
{
    writer.enter(kind, offset(stretch.start));
    writer.walk.open.push(kind);
}

/// Closes the innermost open construct and any sections inside it.
fn leave_construct<I>(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        impl ryo_language::TreeRead,
        impl FileViewServicePort<Instruments = I>,
    >,
    stretch: Stretch,
) where
    I: ryo_language::Instruments,
{
    let depth = Count::from(writer.walk.open.len());
    close_sections(writer, Closing::Within(depth));
    writer.fill_to(offset(stretch.end));
    writer.clear_pending();
    if writer.walk.open.pop().is_some() {
        writer.leave();
    }
}

/// Emits a leaf event token with optional decoded text.
fn emit_event<I>(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        impl ryo_language::TreeRead,
        impl FileViewServicePort<Instruments = I>,
    >,
    event: &Event<'_>,
    within: Within,
    stretch: Stretch,
    decoded: Option<NameText<'_>>,
) where
    I: ryo_language::Instruments,
{
    if let Some(kind) = event_kind(event, within) {
        let start = offset(stretch.start);
        let end = offset(stretch.end);
        match decoded {
            Some(text) => writer.decoded(kind, start, end, text),
            None => writer.token(kind, start, end),
        }
    }
}

/// Dispatches one parser event into `writer`, updating `within` state.
fn handle_event<I>(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        impl ryo_language::TreeRead,
        impl FileViewServicePort<Instruments = I>,
    >,
    within: &mut Within,
    event: &Event<'_>,
    stretch: Stretch,
) where
    I: ryo_language::Instruments,
{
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
                open_section(writer, level_of(*level), stretch);
            }
            enter_construct(writer, tag_kind(tag), stretch);
            if let Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } = tag {
                writer.set_pending(NameText::from(dest_url.as_ref()));
            } else if let Tag::FootnoteDefinition(label) = tag {
                writer.set_pending(NameText::from(label.as_ref()));
            } else if let Tag::Heading { level, .. } = tag {
                writer.set_pending(depth_of(*level));
            } else {
                writer.clear_pending();
            }
        }
        Event::End(end) => {
            if matches!(end, TagEnd::CodeBlock | TagEnd::HtmlBlock) {
                *within = Within::Prose;
            }
            leave_construct(writer, stretch);
        }
        Event::Text(text) => {
            let decoded = (*within == Within::Code).then_some(NameText::from(text.as_ref()));
            emit_event(writer, event, *within, stretch, decoded);
        }
        Event::Code(code) => emit_event(
            writer,
            event,
            *within,
            stretch,
            Some(NameText::from(code.as_ref())),
        ),
        Event::InlineMath(_)
        | Event::DisplayMath(_)
        | Event::Html(_)
        | Event::InlineHtml(_)
        | Event::FootnoteReference(_)
        | Event::SoftBreak
        | Event::HardBreak
        | Event::Rule
        | Event::TaskListMarker(_) => emit_event(writer, event, *within, stretch, None),
    }
}

impl<
    I: ryo_language::Instruments,
    S: ryo_language::Trees + Send + Sync + 'static,
    V: FileViewServicePort<Instruments = I>,
> SyntaxOutboundPort<I> for SyntaxPulldownCmarkAdapter<I, S, V>
{
    type Scratch = ParserScratch;
    type Reader<'a, Tree: ryo_language::TreeRead> = SyntaxPulldownCmarkReader<'a, Tree, I, S, V>;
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
    Tree: ryo_language::TreeRead,
    I: ryo_language::Instruments,
    S: ryo_language::Trees + Send + Sync,
    V: FileViewServicePort<Instruments = I>,
> SyntaxReadServicePort for SyntaxPulldownCmarkReader<'_, Tree, I, S, V>
{
    fn read(
        &mut self,
        request: &ryo_language::WalkRequest<'_>,
    ) -> Result<(), ryo_language::WalkError> {
        let ParserScratch { decodings, walk } = &mut *self.scratch;
        decodings.places.clear();
        decodings.text.0.clear();
        let builder = &mut *self.builder;
        let bytes: &[u8] = request.source.into();
        let mark = self
            .parser
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxPulldownCmarkAdapter.read)
            )));
        let content = MarkdownText(<&str>::from(
            self.parser.source.readable_text(request.source).0,
        ));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Root)),
            field_bits(Field::None),
            Offset::from(0_u32),
        );
        let parser = Parser::new_ext(content.0, OPTIONS);
        walk.definitions.clear();
        walk.definition_labels.0.clear();
        for (label, definition) in parser.reference_definitions().iter() {
            let label_start = walk.definition_labels.0.len();
            walk.definition_labels.0.push_str(label);
            let label_end = walk.definition_labels.0.len();
            walk.definitions.push(DefinitionRecord {
                start: offset(Count::from(definition.span.start)),
                end: offset(Count::from(definition.span.end)),
                label: TextSlice {
                    start: Count::from(label_start),
                    end: Count::from(label_end),
                },
            });
        }
        walk.definitions.sort_unstable_by_key(|record| record.start);
        walk.open.clear();
        walk.sections.clear();
        walk.pending_state = PendingCarry::Empty;

        let mut writer =
            NumberedWriter::new(&self.parser.view, builder, request.source, decodings, walk);
        let mut within = Within::Prose;
        for (each, range) in parser.into_offset_iter() {
            let stretch = Stretch {
                start: Count::from(range.start),
                end: Count::from(range.end),
            };
            handle_event(&mut writer, &mut within, &each, stretch);
        }
        let read = Count::from(content.0.len());
        while !writer.walk.open.is_empty() {
            leave_construct(
                &mut writer,
                Stretch {
                    start: read,
                    end: read,
                },
            );
        }
        close_sections(&mut writer, Closing::Every);
        writer.finish(offset(read), offset(Count::from(bytes.len())));

        let accepted = content.0.len() == bytes.len();
        if !accepted {
            writer.builder.diagnose(
                offset(read),
                offset(Count::from(bytes.len())),
                NameText::from(NOT_UTF8),
            );
        }
        writer.builder.set_syntax_acceptance(if accepted {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}
