//! A fixture parser for a package clause and unreadable input.

use crate::domain::extras::types::Extra;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{FileTreeWriter, Instruments, Offset, WalkError, WalkRequest};

/// Parse a fixture independently of tree-sitter.
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Choose the independent parser for contract tests.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ();
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I>;
}

/// The fixture parser writes directly to the borrowed destination.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I> {
    /// File tree for this visit.
    out: GoTreeWriter<'a, 'tree, I>,
}

impl<'a, 'tree, I> From<(&'a SyntaxFake, &'a mut FileTreeWriter<'tree, I>, &'a mut ())>
    for SyntaxFakeReader<'a, 'tree, I>
{
    fn from(
        (SyntaxFake, builder, ()): (&'a SyntaxFake, &'a mut FileTreeWriter<'tree, I>, &'a mut ()),
    ) -> Self {
        Self {
            out: GoTreeWriter { builder },
        }
    }
}

impl<I: Instruments> SyntaxReadServicePort for SyntaxFakeReader<'_, '_, I> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let source: &[u8] = request.source.into();
        let at = |index: usize| Offset::from(u32::try_from(index).expect("small fixture"));
        let end = at(source.len());
        let out = &mut self.out;
        out.enter(Kind::Node(Node::File), at(0));
        match source
            .strip_prefix(b"package ")
            .and_then(|tail| tail.strip_suffix(b"\n"))
        {
            Some(name) => {
                let keyword = b"package".len();
                let start = keyword + 1;
                let stop = start + name.len();
                out.token(Kind::Token(Token::Package), at(0), at(keyword), None);
                out.token(Kind::Extra(Extra::Whitespace), at(keyword), at(start), None);
                out.enter(Kind::Node(Node::Ident), at(start));
                out.token(Kind::Token(Token::Ident), at(start), at(stop), None);
                out.leave(at(stop));
                out.token(Kind::Extra(Extra::Whitespace), at(stop), end, None);
            }
            None if source.is_empty() => {}
            None => {
                out.token(Kind::Extra(Extra::Error), at(0), end, None);
                out.diagnose("unreadable package".into(), at(0), end);
            }
        }
        out.leave(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
