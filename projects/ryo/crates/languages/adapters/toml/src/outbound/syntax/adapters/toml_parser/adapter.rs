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

use super::writer::service::ParseEvents;
use crate::domain::file_view::types::{Decodings, ParserScratch};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{FileTreeWriter, WalkError};

/// The `toml_parser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxTomlParserAdapter<I, W> {
    /// Measures the complete port call.
    instruments: I,
    /// Provider-selected event pass.
    writer: W,
}
impl<I: ryo_language::Instruments, W: ParseEvents<I>> SyntaxTomlParserAdapter<I, W> {
    /// Bind the provider's event pass and measuring kit.
    pub(in crate::outbound::syntax) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}
impl<I: ryo_language::Instruments, W: ParseEvents<I> + Send + Sync> SyntaxOutboundPort<I>
    for SyntaxTomlParserAdapter<I, W>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) -> Result<(), WalkError> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxTomlParserAdapter.read)
            )));
        self.writer.parse_events(text, decodings, scratch, builder);
        self.instruments.leave(mark, &[]);
        Ok(())
    }
}
