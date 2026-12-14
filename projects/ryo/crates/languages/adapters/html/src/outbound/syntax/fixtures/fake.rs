//! The fake of the `syntax` port: what the language's tests stand in for it with.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{
    FieldCode, FileTreeWriter, Instruments, Offset, TreeWrite as _, WalkError, WalkRequest,
};

/// Read nonempty plain text as one character token.
pub(crate) struct SyntaxFake;

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ();
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I>;
}

/// Write the fixture token to the destination selected for this file.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I> {
    /// Destination for this visit.
    builder: &'a mut FileTreeWriter<'tree, I>,
}

impl<'a, 'tree, I> From<(&'a SyntaxFake, &'a mut FileTreeWriter<'tree, I>, &'a mut ())>
    for SyntaxFakeReader<'a, 'tree, I>
{
    fn from(
        (SyntaxFake, builder, ()): (&'a SyntaxFake, &'a mut FileTreeWriter<'tree, I>, &'a mut ()),
    ) -> Self {
        Self { builder }
    }
}

impl<I: Instruments> SyntaxReadServicePort for SyntaxFakeReader<'_, '_, I> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let builder = &mut *self.builder;
        let text: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(text.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        builder.enter_node(kind_bits(Kind::Node(Node::SourceFile)), no_field, start);
        if !text.is_empty() {
            builder.token(
                kind_bits(Kind::Token(Token::Characters)),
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
