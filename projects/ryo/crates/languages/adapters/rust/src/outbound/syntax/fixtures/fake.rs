//! The fake of the `syntax` port: replays trees written by hand (`script.rs`) into the bound file tree.
use super::script;
use super::script::Piece;
use crate::domain::syntax::types::ParserScratch;
use ryo_language::Instruments;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// Fake syntax adapter that replays the scripted tree spelling the input.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxFake(pub(crate) Vec<Piece>);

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
