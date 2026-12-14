//! The fake of the `syntax` port: what the language's tests stand in for it with.

use super::super::interface::SyntaxOutboundPort;
use super::super::types::SyntaxSource;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, FileTreeWriter, Offset, SourcePath, TreeWrite as _, WalkError};

/// What the language's tests stand in for `syntax` with: it reads any text as a file holding one token, the whole text.
pub(crate) struct SyntaxFake;

impl SyntaxOutboundPort for SyntaxFake {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        _at: SourcePath<'_>,
        builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    ) -> Result<(), WalkError> {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        builder.enter_node(kind_bits(Kind::Node(Node::SourceFile)), no_field, start);
        builder.token(
            kind_bits(Kind::Token(Token::Characters)),
            no_field,
            start,
            end,
        );
        builder.leave_node(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
