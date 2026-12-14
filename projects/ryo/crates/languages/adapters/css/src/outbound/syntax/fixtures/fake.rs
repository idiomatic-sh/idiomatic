//! The fake of the `syntax` port: what the language's tests stand in for it with.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{FileTreeWriter, NameText, Offset, SyntaxAcceptance, TreeWrite as _};

/// A fixture parser for comment-only files and invalid bytes.
pub(crate) struct SyntaxFake<V>(pub(crate) V);

impl<I: ryo_language::Instruments, V: FileViewServicePort<I>> SyntaxOutboundPort<I>
    for SyntaxFake<V>
{
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I, V>;
}

/// Binds the parser to the worker's buffers and this file's writer.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I, V> {
    /// Dependencies selected for this worker.
    parser: &'a SyntaxFake<V>,
    /// Destination for this file's syntax.
    builder: &'a mut FileTreeWriter<'tree, I>,
    /// Workspace reused across reads.
    scratch: &'a mut ParserScratch,
}

impl<'a, 'tree, I, V>
    From<(
        &'a SyntaxFake<V>,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch,
    )> for SyntaxFakeReader<'a, 'tree, I, V>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxFake<V>,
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

impl<I: ryo_language::Instruments, V: FileViewServicePort<I>> SyntaxReadServicePort
    for SyntaxFakeReader<'_, '_, I, V>
{
    fn read(
        &mut self,
        request: &ryo_language::WalkRequest<'_>,
    ) -> Result<(), ryo_language::WalkError> {
        let scratch = &mut *self.scratch;
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        let builder = &mut *self.builder;
        let bytes: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let none = field_bits(Field::None);
        builder.enter_node(kind_bits(Kind::Node(Node::Stylesheet)), none, start);
        let acceptance = if let Ok(text) = std::str::from_utf8(bytes) {
            if let Some(comment) = text
                .strip_prefix("/*")
                .and_then(|body| body.strip_suffix("*/"))
            {
                builder.token(kind_bits(Kind::Extra(Extra::Comment)), none, start, end);
                self.parser
                    .0
                    .record(&mut scratch.decodings, start, end, NameText::from(comment));
            }
            SyntaxAcceptance::Accepted
        } else {
            builder.token(kind_bits(Kind::Extra(Extra::Error)), none, start, end);
            builder.diagnose(start, end, NameText::from("invalid UTF-8"));
            SyntaxAcceptance::Rejected
        };
        builder.leave_node(end);
        builder.set_syntax_acceptance(acceptance);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
