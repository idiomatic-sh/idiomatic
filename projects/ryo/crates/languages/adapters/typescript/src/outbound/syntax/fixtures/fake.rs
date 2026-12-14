//! The fake of the `syntax` port: what tests stand in for it with.

use crate::domain::file_view::interface::{LazyFactsServicePort, ScriptParserServicePort};
use crate::domain::file_view::types::{FlowFacts, PatternFacts, SemanticFacts, TokenSpellings};
use crate::domain::file_view::types::{FlowInput, FlowScope, ParserScratch, ScriptInput};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Dialect, Kind, ScriptPath};
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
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

/// A fixture parser for single comments, invalid bytes and simple identifier tokens.
#[derive(Debug, Default)]
pub(crate) struct SyntaxFake;

impl<I: ryo_language::Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ParserScratch<()>;
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I>;
}

/// A single visit to a file using the worker's parser storage.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I> {
    /// Explicit grammar selected by the walk.
    dialect: Option<Dialect>,
    /// Numbered syntax output.
    builder: &'a mut FileTreeWriter<'tree, I>,
    /// Storage retained across visits.
    scratch: &'a mut ParserScratch<()>,
}

impl<'a, 'tree, I>
    From<(
        &'a SyntaxFake,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch<()>,
    )> for SyntaxFakeReader<'a, 'tree, I>
{
    fn from(
        (_parser, builder, scratch): (
            &'a SyntaxFake,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut ParserScratch<()>,
        ),
    ) -> Self {
        Self {
            builder,
            scratch,
            dialect: None,
        }
    }
}

impl<I: ryo_language::Instruments> ScriptParserServicePort<I> for SyntaxFake {
    fn with_dialect<'a, 'tree>(
        reader: Self::Reader<'a, 'tree>,
        dialect: Dialect,
    ) -> Self::Reader<'a, 'tree>
    where
        'tree: 'a,
    {
        SyntaxFakeReader {
            dialect: Some(dialect),
            ..reader
        }
    }
}

impl<I: ryo_language::Instruments> SyntaxReadServicePort for SyntaxFakeReader<'_, '_, I> {
    fn read(&mut self, request: &ryo_language::WalkRequest<'_>) -> Result<(), WalkError> {
        let _dialect = self
            .dialect
            .or_else(|| ScriptPath(request.path).into())
            .ok_or(WalkError::Unsupported)?;
        let text: &[u8] = request.source.into();
        let builder = &mut *self.builder;
        let buffers = &mut self.scratch.walk;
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
        let end = Offset::from(u32::try_from(text.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        builder.enter_node(kind_bits(Kind::Node(Node::Program)), no_field, start);
        let acceptance = if std::str::from_utf8(text).is_err() {
            builder.token(
                kind_bits(Kind::Extra(crate::domain::extras::types::Extra::Error)),
                no_field,
                start,
                end,
            );
            builder.diagnose(start, end, NameText::from("invalid UTF-8"));
            SyntaxAcceptance::Rejected
        } else {
            if !text.is_empty() {
                let kind = if text.starts_with(b"//") {
                    Kind::Token(Token::Line)
                } else if text.starts_with(b"/*") && text.ends_with(b"*/") {
                    Kind::Token(Token::Block)
                } else {
                    Kind::Token(Token::Identifier)
                };
                builder.token(kind_bits(kind), no_field, start, end);
            }
            SyntaxAcceptance::Accepted
        };
        builder.leave_node(end);
        builder.set_syntax_acceptance(acceptance);
        Ok(())
    }
}

impl<I: ryo_language::Instruments> LazyFactsServicePort<I> for SyntaxFake {
    type Projection = ();

    fn read_semantics(
        &self,
        _script: ScriptInput<'_>,
        _tree: &FileTree<I>,
        _scratch: &mut Self::Projection,
        out: &mut SemanticFacts,
    ) {
        out.references.clear();
        out.redeclarations.clear();
        out.diagnostics.clear();
    }

    fn read_flow(
        &self,
        input: FlowInput<'_>,
        _tree: &FileTree<I>,
        _scratch: &mut Self::Projection,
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
        _text: ryo_language::ByteSlice<'_>,
        _tree: &FileTree<I>,
        _decoded: &TokenSpellings,
        _semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    ) {
        out.carriers.clear();
        out.elements.clear();
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: |texts, out| FakeIdentifierTest.classify(texts, out),
            columns: &[],
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
