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

use super::types::TomlPasses;
use super::walk::service::{Numbered, PublishDiagnostics as _};
use super::writer::service::ParseEvents as _;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{Count, FileTreeWriter, Offset, TreeWrite as _, WalkError};

/// The `toml_parser` syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxTomlParserAdapter<I, S, V> {
    /// Parser passes bound to the provider kit and source reader.
    passes: TomlPasses<I, S>,
    /// Token decoder storage selected for this worker.
    view: V,
}

impl<I, S, V> SyntaxTomlParserAdapter<I, S, V> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(instruments: I, view: V, source: S) -> Self {
        Self {
            view,
            passes: TomlPasses {
                instruments,
                source,
            },
        }
    }
}

impl<
    I: ryo_language::Instruments,
    S: ryo_language::Trees + Send + Sync + 'static,
    V: crate::domain::file_view::interface::FileViewServicePort<I>,
> SyntaxOutboundPort<I> for SyntaxTomlParserAdapter<I, S, V>
{
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = SyntaxTomlParserReader<'a, 'tree, I, S, V>;
}

/// The worker and output writer for this visit.
pub(super) struct SyntaxTomlParserReader<'a, 'tree, I, S, V> {
    /// Shared parser configuration.
    parser: &'a SyntaxTomlParserAdapter<I, S, V>,
    /// Engine destination for this visit.
    builder: &'a mut FileTreeWriter<'tree, I>,
    /// Only the parser owns these buffers during this visit.
    scratch: &'a mut ParserScratch,
}

impl<'a, 'tree, I, S, V>
    From<(
        &'a SyntaxTomlParserAdapter<I, S, V>,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch,
    )> for SyntaxTomlParserReader<'a, 'tree, I, S, V>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxTomlParserAdapter<I, S, V>,
            &'a mut FileTreeWriter<'tree, I>,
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
    I: ryo_language::Instruments,
    S: ryo_language::Trees + Send + Sync,
    V: crate::domain::file_view::interface::FileViewServicePort<I>,
> SyntaxReadServicePort for SyntaxTomlParserReader<'_, '_, I, S, V>
{
    fn read(&mut self, request: &ryo_language::WalkRequest<'_>) -> Result<(), WalkError> {
        let scratch = &mut *self.scratch;
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        let builder = &mut *self.builder;
        let bytes: &[u8] = request.source.into();
        let mark = self
            .parser
            .passes
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxTomlParserAdapter.read)
            )));
        builder.enter_node(
            kind_bits(Kind::Node(Node::Toml)),
            field_bits(Field::None),
            Offset::from(0_u32),
        );
        let parsed = self.parser.passes.parse_events(
            Numbered::new(
                &self.parser.view,
                builder,
                &mut scratch.decodings,
                &mut scratch.numbered_open,
            ),
            request.source,
            &mut scratch.writer_open,
            &mut scratch.held,
            &mut scratch.decode_buf,
            &mut scratch.digit_buf,
        );
        self.parser.passes.publish(parsed, Count::from(bytes.len()));
        self.parser.passes.instruments.leave(mark, &[]);
        Ok(())
    }
}
