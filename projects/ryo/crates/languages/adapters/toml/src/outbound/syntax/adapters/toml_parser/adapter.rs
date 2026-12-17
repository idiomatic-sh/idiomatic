//! The syntax port, implemented with `toml_parser`, the parser of the `toml` crate, for TOML 1.1: its events are written straight
//! into the file tree, with no document built. The parser gives a flat stream of events, every byte of the file in one of them;
//! the adapter opens a node for each construct the events open (a table, a key-value, a key, an array, an inline table) and closes it
//! where the construct ends. White space and comments between the parts of a key stay in the key; those after its last part are
//! written after the key is closed. Arrays and inline tables nest no deeper than the `toml` crate reads, and the parser is told to
//! stop there.
//!
//! What the library says of the document is its diagnostics: the `toml` crate's recoverable parse reads the same text and reports
//! every error of syntax and of meaning (a duplicate key, a table defined twice, an inline table extended, a date that is none), each
//! where it is, and a document it finds no error in is read as values, which says what is wrong with a number. The library's decoder reads every key and string; what it decodes cleanly is recorded for the readers of the file.
//! The library's names stop here; what leaves is the language's own `Kind`.

use super::writer::TomlWriter;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Field, Kind};
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// The `toml_parser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxTomlParserAdapter<I, S, V> {
    /// The worker's measurement kit.
    instruments: I,
    /// Source prefix reader selected by the worker.
    source: S,
    /// Token decoder storage selected for this worker.
    view: V,
}

impl<I, S, V> SyntaxTomlParserAdapter<I, S, V> {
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
    SyntaxReadServicePort<I> for SyntaxTomlParserAdapter<I, S, V>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxTomlParserReader<'a, Tree, I, S, V>;
}

/// The worker and output writer for this visit.
pub(super) struct SyntaxTomlParserReader<'a, Tree, I, S, V> {
    /// Shared parser configuration.
    parser: &'a SyntaxTomlParserAdapter<I, S, V>,
    /// Engine destination for this visit.
    builder: &'a mut Tree,
    /// Only the parser owns these buffers during this visit.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree, I, S, V>
    From<(
        &'a SyntaxTomlParserAdapter<I, S, V>,
        &'a mut Tree,
        &'a mut ParserScratch,
    )> for SyntaxTomlParserReader<'a, Tree, I, S, V>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxTomlParserAdapter<I, S, V>,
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
> BoundSyntaxServicePort for SyntaxTomlParserReader<'_, Tree, I, S, V>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let scratch = &mut *self.scratch;
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        let builder = &mut *self.builder;
        let bytes: &[u8] = request.source.into();
        let mark = self.parser.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxTomlParserAdapter.read)
        )));
        builder.enter_node(
            types::kind_bits(Kind::Node(Node::Toml)),
            FieldCode::from(Field::None),
            Offset::from(0_u32),
        );
        let mut writer = TomlWriter::new(
            &self.parser.instruments,
            &self.parser.source,
            &self.parser.view,
            builder,
            scratch,
        );
        let parsed = writer.parse_events(request.source);
        writer.publish(parsed, Count::from(bytes.len()));
        self.parser.instruments.leave(mark, &[]);
        Ok(())
    }
}
