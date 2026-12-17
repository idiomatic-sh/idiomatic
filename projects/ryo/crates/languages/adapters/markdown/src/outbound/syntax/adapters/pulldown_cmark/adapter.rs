//! The syntax port, implemented with `pulldown-cmark`, the `CommonMark` pull parser: its events are written straight into the file
//! tree, with no intermediate document built. The parser gives a flat stream of events, each with the bytes it spans: a `Start` and an `End`
//! for each construct, and one event for each piece of text, code, HTML or break. The adapter opens a node for each construct and
//! writes a token for each other event; the bytes no event spans (the markers of blocks and spans, indentation, fences, link
//! destinations, the definitions of link references, blank lines) are tokens of their own, white space or markup, so the tokens
//! read back the whole file. A heading opens a section, a node the parser does not give, that holds it and the blocks after it up to
//! the next heading as deep or shallower among the same blocks, and ends where its last block ends. The code a code block holds and the code of a span are written with the text the library read from
//! them. The library's names stop here; what leaves is the language's own `Kind`.

use super::constants::{NOT_UTF8, OPTIONS};
use super::types::{MarkdownText, Stretch, Within};
use super::writer::{self, NumberedWriter};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::file_view::types::{DefinitionRecord, PendingCarry, TextSlice};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Field, Kind};
use pulldown_cmark::Parser;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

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
> BoundSyntaxServicePort for SyntaxPulldownCmarkReader<'_, Tree, I, S, V>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let ParserScratch { decodings, walk } = &mut *self.scratch;
        decodings.places.clear();
        decodings.text.0.clear();
        let builder = &mut *self.builder;
        let bytes: &[u8] = request.source.into();
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxPulldownCmarkAdapter.read)
        )));
        let content = MarkdownText(<&str>::from(
            self.parser.source.readable_text(request.source).0,
        ));
        builder.enter_node(
            types::kind_bits(Kind::Node(Node::Root)),
            FieldCode::from(Field::None),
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
                start: writer::offset(Count::from(definition.span.start)),
                end: writer::offset(Count::from(definition.span.end)),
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
            writer.handle_event(&mut within, &each, stretch);
        }
        let read = Count::from(content.0.len());
        writer.finish(read, writer::offset(Count::from(bytes.len())));

        let accepted = content.0.len() == bytes.len();
        if !accepted {
            writer.builder.diagnose(
                writer::offset(read),
                writer::offset(Count::from(bytes.len())),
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
