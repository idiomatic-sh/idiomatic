//! The fake of the `syntax` port: replays trees written by hand (`script.rs`) into any `Output`.

use super::script::{Piece, replay_output, text_of};
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{SourceWords, WalkError};

/// Fake syntax adapter that replays the scripted tree spelling the input.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxFake(pub(crate) Vec<Piece>);

impl SyntaxOutboundPort for SyntaxFake {
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn read(&self, text: SyntaxSource<'_>, out: &mut impl Output) -> Result<(), WalkError> {
        let tree = self
            .0
            .iter()
            .find(|piece| text_of(piece).as_bytes() == text.0)
            .expect("syntax fake needs a script spelling the requested source");
        replay_output(tree, out);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
