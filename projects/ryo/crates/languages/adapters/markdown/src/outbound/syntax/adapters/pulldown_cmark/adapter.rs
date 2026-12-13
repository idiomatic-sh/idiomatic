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
use super::writer::{NumberedWriter, NumberedWriters};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::RecordDecoded;
use crate::domain::file_view::types::{
    Decodings, DefinitionRecord, OpenSection, PendingCarry, TextSlice, WalkBuffers,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind, Level};
use crate::domain::syntax::{interface::Syntax, service::kind_bits};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use ryo_language::{
    ByteSlice, Count, FileTreeWriter, NameText, Offset, SyntaxAcceptance, TreeWrite as _, Trees,
};

/// The `pulldown_cmark` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxPulldownCmarkAdapter<I, R, T, G> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Token text recorder shared by all numbered writers.
    writers: NumberedWriters<R, G>,
    /// Reads the valid UTF-8 source prefix.
    source: T,
}

impl<I: ryo_language::Instruments, R: RecordDecoded, T: Trees, G: Syntax>
    SyntaxPulldownCmarkAdapter<I, R, T, G>
{
    /// Bind parser dependencies once per provider.
    pub(crate) const fn new(instruments: I, decoded: R, source: T, grammar: G) -> Self {
        Self {
            instruments,
            writers: NumberedWriters::new(decoded, grammar),
            source,
        }
    }
}

/// The offset of a byte index of the text.
fn offset(index: Count) -> Offset {
    Offset::from(u32::try_from(usize::from(index)).unwrap_or(u32::MAX))
}

/// Closes open sections according to `closing`, leaving each section node where its last block ended.
fn close_sections(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        '_,
        impl ryo_language::Instruments,
        impl RecordDecoded,
        impl Syntax,
    >,
    closing: Closing,
) {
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
fn open_section(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        '_,
        impl ryo_language::Instruments,
        impl RecordDecoded,
        impl Syntax,
    >,
    level: Level,
    stretch: Stretch,
) {
    let depth = Count::from(writer.walk.open.len());
    close_sections(writer, Closing::Heading { depth, level });
    writer.enter(Kind::Extra(Extra::Section), offset(stretch.start));
    writer.walk.sections.push(OpenSection { level, depth });
}

/// Opens a construct node of `kind` at `stretch.start`.
fn enter_construct(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        '_,
        impl ryo_language::Instruments,
        impl RecordDecoded,
        impl Syntax,
    >,
    kind: Kind,
    stretch: Stretch,
) {
    writer.enter(kind, offset(stretch.start));
    writer.walk.open.push(kind);
}

/// Closes the innermost open construct and any sections inside it.
fn leave_construct(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        '_,
        impl ryo_language::Instruments,
        impl RecordDecoded,
        impl Syntax,
    >,
    stretch: Stretch,
) {
    let depth = Count::from(writer.walk.open.len());
    close_sections(writer, Closing::Within(depth));
    writer.fill_to(offset(stretch.end));
    writer.clear_pending();
    if writer.walk.open.pop().is_some() {
        writer.leave();
    }
}

/// Emits a leaf event token with optional decoded text.
fn emit_event(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        '_,
        impl ryo_language::Instruments,
        impl RecordDecoded,
        impl Syntax,
    >,
    event: &Event<'_>,
    within: Within,
    stretch: Stretch,
    decoded: Option<NameText<'_>>,
) {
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
fn handle_event(
    writer: &mut NumberedWriter<
        '_,
        '_,
        '_,
        '_,
        impl ryo_language::Instruments,
        impl RecordDecoded,
        impl Syntax,
    >,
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
    R: RecordDecoded + Send + Sync,
    T: Trees + Send + Sync,
    G: Syntax + Send + Sync,
> SyntaxOutboundPort<I> for SyntaxPulldownCmarkAdapter<I, R, T, G>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        walk: &mut WalkBuffers,
        builder: &mut FileTreeWriter<'_, I>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxPulldownCmarkAdapter.read)
            )));
        let content = MarkdownText(<&str>::from(
            self.source.readable_text(ByteSlice::from(text.0)).0,
        ));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Root)),
            self.writers.grammar.field_bits(Field::None),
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

        let mut writer = self
            .writers
            .open(builder, ByteSlice::from(text.0), decodings, walk);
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
        writer.finish(offset(read), offset(Count::from(text.0.len())));

        let accepted = content.0.len() == text.0.len();
        if !accepted {
            writer.builder.diagnose(
                offset(read),
                offset(Count::from(text.0.len())),
                NameText::from(NOT_UTF8),
            );
        }
        writer.builder.set_syntax_acceptance(if accepted {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.instruments.leave(mark, &[]);
    }
}
