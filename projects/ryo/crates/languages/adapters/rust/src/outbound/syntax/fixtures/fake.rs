//! The fake of the `syntax` port: replays trees written by hand (`script.rs`) into the bound file tree.

use super::script::{Piece, replay_output, text_of};
use crate::domain::syntax::types::ParserScratch;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{FileTreeWriter, Instruments, WalkError, WalkRequest};

/// Fake syntax adapter that replays the scripted tree spelling the input.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxFake(pub(crate) Vec<Piece>);

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I>;
}

/// Script and destination for one file.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I> {
    /// Available scripted inputs.
    worker: Option<&'a SyntaxFake>,
    /// Target supplied by the engine.
    writer: &'a mut FileTreeWriter<'tree, I>,
    /// Token positions for subsequent field classification.
    scratch: &'a mut ParserScratch,
}

impl<'a, 'tree, I>
    From<(
        &'a SyntaxFake,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch,
    )> for SyntaxFakeReader<'a, 'tree, I>
{
    fn from(
        (worker, writer, scratch): (
            &'a SyntaxFake,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self {
            worker: Some(worker),
            writer,
            scratch,
        }
    }
}

impl<I: Instruments> SyntaxReadServicePort for SyntaxFakeReader<'_, '_, I> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let worker = self.worker.take().ok_or(WalkError::Unsupported)?;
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
