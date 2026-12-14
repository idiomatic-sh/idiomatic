//! The fake of the `syntax` port: what the language's tests stand in for it with.

use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{FileTreeWriter, Offset, TreeWrite as _};

/// What the language's tests stand in for `syntax` with: it reads any text as a document holding one paragraph of text.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Build the fixture parser.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: ryo_language::Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I>;
}

/// The fake borrows exactly the parser buffers and writer of the active visit.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I> {
    /// The file tree for this visit.
    builder: &'a mut FileTreeWriter<'tree, I>,
    /// Reused parser storage.
    scratch: &'a mut ParserScratch,
}

impl<'a, 'tree, I>
    From<(
        &'a SyntaxFake,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch,
    )> for SyntaxFakeReader<'a, 'tree, I>
{
    fn from(
        (SyntaxFake, builder, scratch): (
            &'a SyntaxFake,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self { builder, scratch }
    }
}

impl<I: ryo_language::Instruments> SyntaxReadServicePort for SyntaxFakeReader<'_, '_, I> {
    fn read(
        &mut self,
        request: &ryo_language::WalkRequest<'_>,
    ) -> Result<(), ryo_language::WalkError> {
        self.scratch.decodings.places.clear();
        self.scratch.decodings.text.0.clear();
        self.scratch.walk.definition_labels.0.clear();
        self.scratch.walk.definitions.clear();
        self.scratch.walk.pending_state = crate::domain::file_view::types::PendingCarry::Empty;
        let builder = &mut *self.builder;
        let text: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(text.len()).expect("small fixture"));
        let start = Offset::from(0_u32);
        let none = field_bits(Field::None);
        builder.enter_node(kind_bits(Kind::Node(Node::Root)), none, start);
        if let Err(err) = std::str::from_utf8(text) {
            let bad = Offset::from(u32::try_from(err.valid_up_to()).expect("small fixture"));
            if bad > start {
                builder.enter_node(kind_bits(Kind::Node(Node::Paragraph)), none, start);
                builder.token(kind_bits(Kind::Node(Node::Text)), none, start, bad);
                builder.leave_node(bad);
            }
            builder.token(
                kind_bits(Kind::Extra(crate::domain::extras::types::Extra::Error)),
                none,
                bad,
                end,
            );
            builder.diagnose(bad, end, "invalid UTF-8".into());
            builder.set_syntax_acceptance(ryo_language::SyntaxAcceptance::Rejected);
        } else {
            builder.enter_node(kind_bits(Kind::Node(Node::Paragraph)), none, start);
            builder.token(kind_bits(Kind::Node(Node::Text)), none, start, end);
            builder.leave_node(end);
            builder.set_syntax_acceptance(ryo_language::SyntaxAcceptance::Accepted);
        }
        builder.leave_node(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
