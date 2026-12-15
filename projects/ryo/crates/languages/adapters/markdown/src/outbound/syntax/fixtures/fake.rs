//! The fake of the `syntax` port: what the language's tests stand in for it with.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{ParserScratch, PendingCarry};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::syntax::{service as syntax, types as syntax_types};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{Instruments, Offset, SyntaxAcceptance, TreeRead, WalkError, WalkRequest};

/// What the language's tests stand in for `syntax` with: it reads any text as a document holding one paragraph of text.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Build the fixture parser.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
}

/// The fake borrows exactly the parser buffers and writer of the active visit.
pub(crate) struct SyntaxFakeReader<'a, Tree> {
    /// The file tree for this visit.
    builder: &'a mut Tree,
    /// Reused parser storage.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree> From<(&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch)>
    for SyntaxFakeReader<'a, Tree>
{
    fn from(
        (SyntaxFake, builder, scratch): (&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch),
    ) -> Self {
        Self { builder, scratch }
    }
}

impl<Tree: TreeRead> SyntaxReadServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        self.scratch.decodings.places.clear();
        self.scratch.decodings.text.0.clear();
        self.scratch.walk.definition_labels.0.clear();
        self.scratch.walk.definitions.clear();
        self.scratch.walk.pending_state = PendingCarry::Empty;
        let builder = &mut *self.builder;
        let text: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(text.len()).expect("small fixture"));
        let start = Offset::from(0_u32);
        let none = syntax::field_bits(Field::None);
        builder.enter_node(syntax_types::kind_bits(Kind::Node(Node::Root)), none, start);
        if let Err(err) = std::str::from_utf8(text) {
            let bad = Offset::from(u32::try_from(err.valid_up_to()).expect("small fixture"));
            if bad > start {
                builder.enter_node(
                    syntax_types::kind_bits(Kind::Node(Node::Paragraph)),
                    none,
                    start,
                );
                builder.token(
                    syntax_types::kind_bits(Kind::Node(Node::Text)),
                    none,
                    start,
                    bad,
                );
                builder.leave_node(bad);
            }
            builder.token(
                syntax_types::kind_bits(Kind::Extra(Extra::Error)),
                none,
                bad,
                end,
            );
            builder.diagnose(bad, end, "invalid UTF-8".into());
            builder.set_syntax_acceptance(SyntaxAcceptance::Rejected);
        } else {
            builder.enter_node(
                syntax_types::kind_bits(Kind::Node(Node::Paragraph)),
                none,
                start,
            );
            builder.token(
                syntax_types::kind_bits(Kind::Node(Node::Text)),
                none,
                start,
                end,
            );
            builder.leave_node(end);
            builder.set_syntax_acceptance(SyntaxAcceptance::Accepted);
        }
        builder.leave_node(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
