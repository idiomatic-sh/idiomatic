//! The fake of the `syntax` port: what tests stand in for it with.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{ParserScratch, PatternFacts, SemanticFacts};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Dialect, Kind, ScriptPath};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::SyntaxAcceptance;
use ryo_language::SyntaxProperty;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort as IdentifierTest;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::FileFacts;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::{ByteSpan, FieldCode, TokenDemand, TokenProjection, TokenText};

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
        let end = Offset::from(u32::try_from(text.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let no_field = FieldCode::from(0_u16);
        let demand = builder.token_demand();
        builder.defer_tokens();
        builder.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::Program)),
            no_field,
            start,
        );
        let malformed = std::str::from_utf8(text).is_err();
        if malformed {
            builder.diagnose(start, end, NameText::from("invalid UTF-8"));
            builder.set_syntax_acceptance(SyntaxAcceptance::Rejected);
        } else {
            builder.set_syntax_acceptance(SyntaxAcceptance::Accepted);
        }
        builder.leave_node(end);
        if demand == TokenDemand::WithTokens {
            let _published = builder.materialize_tokens((!text.is_empty()).then(|| {
                let kind = if malformed {
                    Kind::Extra(Extra::Error)
                } else if text.starts_with(b"//") {
                    Kind::Token(Token::Line)
                } else if text.starts_with(b"/*") && text.ends_with(b"*/") {
                    Kind::Token(Token::Block)
                } else {
                    Kind::Token(Token::Identifier)
                };
                TokenProjection {
                    parent: 0_u32.into(),
                    ordinal: 0_u32.into(),
                    kind: syntax_types::kind_bits(kind),
                    field: no_field,
                    span: ByteSpan { start, end },
                    text: TokenText::AsWritten,
                }
            }));
        }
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
    type Native<'a, V: SyntaxVisitServicePort + 'a> = FakeSession<'a, V>;
    fn fact(
        &self,
        _storage: &mut Self::Projection,
        _file: NameText<'_>,
        _: ByteSlice<'_>,
        _: SyntaxProperty,
    ) -> SyntaxValue {
        SyntaxValue::Absent
    }
    type Projection = ();
    type Script<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
    fn release(&self) -> fn(&mut Self::Projection) {
        |()| {}
    }
    fn read_patterns(
        &self,
        _text: ByteSlice<'_>,
        _tree: &FileColumns,
        _semantics: &SemanticFacts,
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

/// The fixture accepts only the empty streaming grammar.
pub(crate) struct FakeSession<'a, V>(&'a mut V);
impl<'a, V> From<(&'a SyntaxFake, &'a mut V, &'a mut ())> for FakeSession<'a, V> {
    fn from((_, sink, ()): (&'a SyntaxFake, &'a mut V, &'a mut ())) -> Self {
        Self(sink)
    }
}
impl<V: SyntaxVisitServicePort> SyntaxSessionServicePort for FakeSession<'_, V> {
    fn visit(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
        _: TokenDemand,
        facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if !<&[u8]>::from(source).is_empty() {
            return Err(WalkError::Unsupported);
        }
        let _comments = self.0.requests(&mut facts.requests)?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
