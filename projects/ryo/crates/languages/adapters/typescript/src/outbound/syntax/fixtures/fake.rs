//! The fake of the `syntax` port: what tests stand in for it with.

use super::super::interface::SyntaxPort;
use super::super::types::{FlowInput, FlowScope, SyntaxSource, WalkBuffers};
use crate::domain::file_view::types::{FlowFacts, PatternFacts, SemanticFacts, TokenSpellings};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Dialect, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{
    FieldCode, FileTree, FileTreeWriter, IdentifierTest, NameText, Offset, SourceWords,
    SyntaxAcceptance, TreeWrite as _, WalkError, WordForm,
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
    type Scratch = ();

    fn read(
        &self,
        text: SyntaxSource<'_>,
        _dialect: Dialect,
        builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
        buffers: &mut WalkBuffers,
        _scratch: &mut Self::Scratch,
    ) -> Result<(), WalkError> {
        buffers.semantics.references.clear();
        buffers.semantics.redeclarations.clear();
        buffers.semantics.diagnostics.clear();
        buffers.flow.blocks.clear();
        buffers.flow.edges.clear();
        buffers.flow.steps.clear();
        buffers.flow.members.clear();
        buffers.patterns.carriers.clear();
        buffers.patterns.elements.clear();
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

    fn read_semantics(
        &self,
        _text: SyntaxSource<'_>,
        _dialect: Dialect,
        _tree: &FileTree<impl ryo_language::Instruments>,
        _scratch: &mut Self::Scratch,
        out: &mut SemanticFacts,
    ) {
        out.references.clear();
        out.redeclarations.clear();
        out.diagnostics.clear();
    }

    fn read_flow(
        &self,
        input: FlowInput<'_>,
        _tree: &FileTree<impl ryo_language::Instruments>,
        _scratch: &mut Self::Scratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        match input.scope {
            FlowScope::GraphOnly => {
                out.blocks.clear();
                out.edges.clear();
            }
            FlowScope::NodesOnly => {
                out.steps.clear();
                out.members.clear();
            }
            FlowScope::Full => {
                out.blocks.clear();
                out.edges.clear();
                out.steps.clear();
                out.members.clear();
            }
        }
        if let Some(sem) = semantics_out {
            sem.references.clear();
            sem.redeclarations.clear();
            sem.diagnostics.clear();
        }
    }

    fn read_patterns(
        &self,
        _text: SyntaxSource<'_>,
        _tree: &FileTree<impl ryo_language::Instruments>,
        _decoded: &TokenSpellings,
        _semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    ) {
        out.carriers.clear();
        out.elements.clear();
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
