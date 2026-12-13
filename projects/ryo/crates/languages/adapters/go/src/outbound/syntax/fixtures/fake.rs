//! The fake of the `syntax` port: what the language's tests stand in for it with.

use super::super::interface::SyntaxOutboundPort;
use super::super::types::SyntaxSource;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::Output as _;
use crate::domain::file_view::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::{FileTreeWriter, Offset};

/// What the language's tests stand in for `syntax` with: it reads any text as a file holding one token of text it could not read, the whole text.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SyntaxFake;

impl SyntaxOutboundPort for SyntaxFake {
    type Scratch = ();

    fn read(
        &self,
        text: SyntaxSource<'_>,
        _scratch: &mut (),
        builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    ) {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let mut out = GoTreeWriter { builder };
        out.enter(Kind::Node(Node::File), Offset::from(0_u32));
        out.token(Kind::Extra(Extra::Error), Offset::from(0_u32), end, None);
        out.leave(end);
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
