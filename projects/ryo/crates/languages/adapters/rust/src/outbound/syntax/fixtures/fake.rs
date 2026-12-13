//! The fake of the `syntax` port: replays a tree written by hand (`script.rs`) into any `Output`.

use super::script::{Piece, replay_output};
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{SourceWords, WalkError};

/// Fake syntax adapter that replays its scripted `Piece` tree.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxFake(pub(crate) Piece);

impl SyntaxOutboundPort for SyntaxFake {
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn read(&self, _text: SyntaxSource<'_>, out: &mut impl Output) -> Result<(), WalkError> {
        replay_output(&self.0, out);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
