//! The fake of the `syntax` port: what the language's tests stand in for it with.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{ParserScratch, PendingCarry};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// What the language's tests stand in for `syntax` with: it reads any text as a document holding one paragraph of text.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Build the fixture parser.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxReadServicePort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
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

impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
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
        let none = FieldCode::from(Field::None);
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
