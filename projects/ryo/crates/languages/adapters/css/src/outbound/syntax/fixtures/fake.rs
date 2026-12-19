//! The fake of the `syntax` port: what the language's tests stand in for it with.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// A fixture parser for comment-only files and invalid bytes.
pub(crate) struct SyntaxFake<V> {
    /// Records the spelling decoded by the fixture parser.
    view: V,
}

impl<V> SyntaxFake<V> {
    /// Bind the same file view used to read the finished tree.
    pub(crate) const fn new(view: V) -> Self {
        Self { view }
    }
}

impl<I: Instruments, V: FileViewServicePort<Instruments = I>> SyntaxReadServicePort<I>
    for SyntaxFake<V>
{
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree, V>;
}

/// Binds the parser to the worker's buffers and this file's writer.
pub(crate) struct SyntaxFakeReader<'a, Tree, V> {
    /// Dependencies selected for this worker.
    parser: &'a SyntaxFake<V>,
    /// Destination for this file's syntax.
    builder: &'a mut Tree,
    /// Workspace reused across reads.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree, V> From<(&'a SyntaxFake<V>, &'a mut Tree, &'a mut ParserScratch)>
    for SyntaxFakeReader<'a, Tree, V>
{
    fn from(
        (parser, builder, scratch): (&'a SyntaxFake<V>, &'a mut Tree, &'a mut ParserScratch),
    ) -> Self {
        Self {
            parser,
            builder,
            scratch,
        }
    }
}

impl<Tree: TreeRead, V: FileViewServicePort> BoundSyntaxServicePort
    for SyntaxFakeReader<'_, Tree, V>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let scratch = &mut *self.scratch;
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        let builder = &mut *self.builder;
        let bytes: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let none = FieldCode::from(Field::None);
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Stylesheet)),
            none,
            start,
        );
        let acceptance = if let Ok(text) = std::str::from_utf8(bytes) {
            if let Some(comment) = text
                .strip_prefix("/*")
                .and_then(|body| body.strip_suffix("*/"))
            {
                builder.token(
                    syntax_types::kind_bits(Kind::Extra(Extra::Comment)),
                    none,
                    start,
                    end,
                );
                self.parser.view.record(
                    &mut scratch.decodings,
                    start,
                    end,
                    NameText::from(comment),
                );
            }
            SyntaxAcceptance::Accepted
        } else {
            builder.token(
                syntax_types::kind_bits(Kind::Extra(Extra::Error)),
                none,
                start,
                end,
            );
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
