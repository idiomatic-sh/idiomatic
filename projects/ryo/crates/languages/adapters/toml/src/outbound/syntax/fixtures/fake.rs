//! The fake of the `syntax` port: what the language's tests stand in for it with.

use super::super::interface::SyntaxPort;
use super::super::types::SyntaxSource;
use crate::domain::file_view::types::{Decodings, ParserScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Syntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{FileTreeWriter, Offset, TreeWrite as _, WalkError};

/// What the language's tests stand in for `syntax` with: it reads any text as a document holding one key-value, whose key is the
/// text itself and whose value is an integer written as nothing.
pub(crate) struct SyntaxFake;

impl<I: ryo_language::Instruments> SyntaxPort<I> for SyntaxFake {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        _decodings: &mut Decodings,
        _scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) -> Result<(), WalkError> {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let none = crate::fixtures::contracts::grammar().field_bits(Field::None);
        builder.enter_node(kind_bits(Kind::Node(Node::Toml)), none, start);
        builder.enter_node(kind_bits(Kind::Node(Node::Keyval)), none, start);
        builder.enter_node(kind_bits(Kind::Node(Node::Key)), none, start);
        builder.token(kind_bits(Kind::Token(Token::UnquotedKey)), none, start, end);
        builder.leave_node(end);
        builder.token(kind_bits(Kind::Token(Token::KeyvalSep)), none, end, end);
        builder.token(kind_bits(Kind::Token(Token::Integer)), none, end, end);
        builder.leave_node(end);
        builder.leave_node(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
