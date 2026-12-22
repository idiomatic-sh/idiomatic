//! The fake of the `syntax` port: replays trees written by hand (`script.rs`) into the bound file tree.
use super::script;
use super::script::Piece;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types::Directive;
use crate::domain::syntax::types::LiteralDecoder;
use crate::domain::syntax::types::ParserScratch;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::SyntaxAcceptance;
use ryo_language::SyntaxProperty;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::FileFacts;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

/// Fake syntax adapter that replays the scripted tree spelling the input.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxFake(pub(crate) Vec<Piece>);

impl SyntaxOutboundPort for SyntaxFake {
    type Native<'a, F: FieldsServicePort + 'a, V: SyntaxVisitServicePort + 'a> = FailedSession;
    fn fact(
        &self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _property: SyntaxProperty,
    ) -> SyntaxValue {
        SyntaxValue::Absent
    }
    fn directives(
        &self,
        _source: ByteSlice<'_>,
        _annotations: &[ScopedAnnotation],
        facts: &mut Vec<Directive>,
    ) {
        facts.clear();
    }
    fn string_decoder(&self) -> LiteralDecoder {
        crate::outbound::syntax::adapters::ra_ap_syntax::fixtures::decoder()
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            let word: &str = (*text).into();
            *slot = if word == "holder" {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

impl<I: Instruments> SyntaxReadServicePort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    fn scratch(&self) -> ParserScratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
}

/// Script and destination for one file.
pub(crate) struct SyntaxFakeReader<'a, Tree> {
    /// Available scripted inputs.
    worker: Option<&'a SyntaxFake>,
    /// Target supplied by the engine.
    writer: &'a mut Tree,
    /// Token positions for subsequent field classification.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree> From<(&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch)>
    for SyntaxFakeReader<'a, Tree>
{
    fn from(
        (worker, writer, scratch): (&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch),
    ) -> Self {
        Self {
            worker: Some(worker),
            writer,
            scratch,
        }
    }
}

impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let worker = self.worker.take().ok_or(WalkError::Library)?;
        let text: &[u8] = request.source.into();
        let tree = worker
            .0
            .iter()
            .find(|piece| script::text_of(piece).as_bytes() == text)
            .expect("syntax fake needs a script spelling the requested source");
        script::replay_output(tree, self.writer, self.scratch);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

impl SyntaxFake {
    /// Bind all expected scripts for this conformance run.
    pub(crate) fn new(scripts: Vec<Piece>) -> Self {
        Self(scripts)
    }
}

/// Session for tests injecting a parser failure before any grammar event.
pub(crate) struct FailedSession;

impl<P, F, V> From<(&P, &F, &mut V)> for FailedSession {
    fn from(_: (&P, &F, &mut V)) -> Self {
        Self
    }
}
impl SyntaxSessionServicePort for FailedSession {
    fn visit(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _demand: TokenDemand,
        _facts: &mut FileFacts,
    ) -> Result<SyntaxAcceptance, WalkError> {
        Err(WalkError::Library)
    }
}
