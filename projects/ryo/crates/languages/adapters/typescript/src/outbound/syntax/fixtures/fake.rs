//! The fake of the `syntax` port: what tests stand in for it with.

use super::super::interface::SyntaxPort;
use super::super::types::{FlowPresence, SyntaxSource, WalkBuffers, Wants};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Dialect, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{
    FieldCode, FileTreeWriter, IdentifierTest, NameText, Offset, SourceWords, SyntaxAcceptance,
    TreeWrite as _, WalkError, WordForm,
};

/// Identifier classifier for `SyntaxFake`.
struct FakeIdentifierTest;

impl IdentifierTest for FakeIdentifierTest {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (word, slot) in texts.iter().zip(out.iter_mut()) {
            let text = <&str>::from(*word);
            *slot = if !text.is_empty()
                && text.chars().all(|character| {
                    character.is_ascii_alphanumeric() || character == '_' || character == '$'
                }) {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

/// Test double for `SyntaxPort` writing a `Program` root and optional single identifier token.
#[derive(Debug, Default)]
pub(crate) struct SyntaxFake;

impl SyntaxPort for SyntaxFake {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        _dialect: Dialect,
        builder: &mut FileTreeWriter<'_>,
        _wants: Wants,
        buffers: &mut WalkBuffers,
    ) -> Result<(), WalkError> {
        buffers.flow.blocks.clear();
        buffers.flow.edges.clear();
        buffers.flow.steps.clear();
        buffers.flow.members.clear();
        buffers.has_flow = FlowPresence::Absent;
        buffers.patterns.clear();
        buffers.decoded.texts.0.clear();
        buffers.decoded.places.clear();
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        builder.set_syntax_acceptance(SyntaxAcceptance::Accepted);
        builder.enter_node(kind_bits(Kind::Node(Node::Program)), no_field, start);
        if !text.0.is_empty() {
            builder.token(
                kind_bits(Kind::Token(Token::Identifier)),
                no_field,
                start,
                end,
            );
        }
        builder.leave_node(end);
        Ok(())
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: &FakeIdentifierTest,
            columns: &[],
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
