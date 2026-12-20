//! The fake of the `syntax` port: what tests stand in for it with.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::FlowSemanticsOutput;
use crate::domain::file_view::types::PatternSemantics;
use crate::domain::file_view::types::{
    FlowFacts, FlowInput, FlowScope, ParserScratch, PatternFacts, ScriptInput, SemanticFacts,
    TokenSpellings,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Dialect, Kind, ScriptPath};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::FieldCode;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort as IdentifierTest;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// A fixture parser for single comments, invalid bytes and simple identifier tokens.
#[derive(Debug, Default)]
pub(crate) struct SyntaxFake;
impl SyntaxFake {
    /// Supply the deterministic parser to a worker.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxReadServicePort<I> for SyntaxFake {
    type Scratch = ParserScratch<()>;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
}

/// A single visit to a file using the worker's parser storage.
pub(crate) struct SyntaxFakeReader<'a, Tree> {
    /// Explicit grammar selected by the walk.
    dialect: Option<Dialect>,
    /// Numbered syntax output.
    builder: &'a mut Tree,
    /// Storage retained across visits.
    scratch: &'a mut ParserScratch<()>,
}

impl<'a, Tree> From<(&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch<()>)>
    for SyntaxFakeReader<'a, Tree>
{
    fn from(
        (_parser, builder, scratch): (&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch<()>),
    ) -> Self {
        Self {
            builder,
            scratch,
            dialect: None,
        }
    }
}

impl<'a, Tree>
    From<(
        &'a SyntaxFake,
        &'a mut Tree,
        &'a mut ParserScratch<()>,
        Dialect,
    )> for SyntaxFakeReader<'a, Tree>
{
    fn from(
        (parser, writer, scratch, dialect): (
            &'a SyntaxFake,
            &'a mut Tree,
            &'a mut ParserScratch<()>,
            Dialect,
        ),
    ) -> Self {
        Self {
            dialect: Some(dialect),
            ..Self::from((parser, writer, scratch))
        }
    }
}
impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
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
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Program)),
            no_field,
            start,
        );
        let acceptance = if std::str::from_utf8(text).is_err() {
            builder.token(
                syntax_types::kind_bits(Kind::Extra(Extra::Error)),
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
                builder.token(syntax_types::kind_bits(kind), no_field, start, end);
            }
            SyntaxAcceptance::Accepted
        };
        builder.leave_node(end);
        builder.set_syntax_acceptance(acceptance);
        Ok(())
    }
}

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

impl SyntaxOutboundPort for SyntaxFake {
    type Projection = ();
    type Script<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
    fn release(&self) -> fn(&mut Self::Projection) {
        |()| {}
    }
    fn readable<'a>(&self, script: ByteSlice<'a>) -> NameText<'a> {
        let bytes = <&[u8]>::from(script);
        let valid = std::str::from_utf8(bytes).unwrap_or_else(|error| {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default()
        });
        NameText::from(valid)
    }

    fn read_semantics(
        &self,
        _script: ScriptInput<'_>,
        _tree: &FileColumns,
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
        _tree: &FileColumns,
        _scratch: &mut Self::Projection,
        out: &mut FlowFacts,
        semantics_out: FlowSemanticsOutput<'_>,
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
        if let FlowSemanticsOutput::Collect(sem) = semantics_out {
            sem.references.clear();
            sem.redeclarations.clear();
            sem.diagnostics.clear();
        }
    }

    fn read_patterns(
        &self,
        _text: ByteSlice<'_>,
        _tree: &FileColumns,
        _decoded: &TokenSpellings,
        _semantics: PatternSemantics<'_>,
        out: &mut PatternFacts,
    ) {
        out.carriers.clear();
        out.elements.clear();
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared { columns: &[] }
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        FakeIdentifierTest.classify(texts, out);
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
