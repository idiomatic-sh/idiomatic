//! The fake of the `syntax` port: what the language's tests stand in for it with.

use super::super::interface::SyntaxOutboundPort;
use super::super::types::SyntaxSource;
use crate::domain::file_view::types::{Decodings, OpenConstruct};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Syntax;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Dialect, Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{FileTreeWriter, Offset, TreeWrite as _};

/// What the language's tests stand in for `syntax` with: it reads any text as a file holding one
/// white space token, the whole text.
pub(crate) struct SyntaxFake<G> {
    /// Field encoding selected by the port fixture.
    grammar: G,
}

impl<I: ryo_language::Instruments, G: Syntax + Send + Sync> SyntaxOutboundPort<I>
    for SyntaxFake<G>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        _dialect: Dialect,
        _decodings: &mut Decodings,
        _open: &mut Vec<OpenConstruct>,
        builder: &mut FileTreeWriter<'_, I>,
    ) {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let none = self.grammar.field_bits(Field::None);
        builder.enter_node(kind_bits(Kind::Node(Node::JsonText)), none, start);
        builder.token(kind_bits(Kind::Token(Token::Ws)), none, start, end);
        builder.leave_node(end);
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
