//! The fake of the `syntax` port: what the language's tests stand in for it with.
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Read nonempty plain text as one character token.
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Select the plain text parser for independent port checks.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxReadServicePort<I> for SyntaxFake {
    type Scratch = ();
    fn scratch(&self) -> Self::Scratch {}
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
}

/// Write the fixture token to the destination selected for this file.
pub(crate) struct SyntaxFakeReader<'a, Tree> {
    /// Destination for this visit.
    builder: &'a mut Tree,
}

impl<'a, Tree> From<(&'a SyntaxFake, &'a mut Tree, &'a mut ())> for SyntaxFakeReader<'a, Tree> {
    fn from((SyntaxFake, builder, ()): (&'a SyntaxFake, &'a mut Tree, &'a mut ())) -> Self {
        Self { builder }
    }
}

impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let builder = &mut *self.builder;
        let text: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(text.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::SourceFile)),
            no_field,
            start,
        );
        if !text.is_empty() {
            builder.token(
                syntax_types::kind_bits(Kind::Token(Token::Characters)),
                no_field,
                start,
                end,
            );
        }
        builder.leave_node(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
