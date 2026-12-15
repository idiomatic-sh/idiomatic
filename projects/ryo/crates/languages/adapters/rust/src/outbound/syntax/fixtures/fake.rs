//! The fake of the `syntax` port: replays trees written by hand (`script.rs`) into the bound file tree.

use super::script::{Piece, replay_output, text_of};
use crate::domain::syntax::types::ParserScratch;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{Instruments, WalkError, WalkRequest};

/// Fake syntax adapter that replays the scripted tree spelling the input.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxFake(pub(crate) Vec<Piece>);

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    type Reader<'a, Tree: ryo_language::TreeRead> = SyntaxFakeReader<'a, Tree>;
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

impl<Tree: ryo_language::TreeRead> SyntaxReadServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let worker = self.worker.take().ok_or(WalkError::Library)?;
        let text: &[u8] = request.source.into();
        let tree = worker
            .0
            .iter()
            .find(|piece| text_of(piece).as_bytes() == text)
            .expect("syntax fake needs a script spelling the requested source");
        replay_output(tree, self.writer, self.scratch);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
