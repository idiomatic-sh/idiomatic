//! A fixture parser for a package clause and unreadable input.

use crate::domain::extras::types::Extra;
use crate::domain::modfile::interface::TreeOutputServicePort as Output;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
/// Parse a fixture independently of tree-sitter.
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Choose the independent parser for contract tests.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxReadServicePort<I> for SyntaxFake {
    type Scratch = ();
    fn scratch(&self) {}
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
}

/// The fixture parser writes directly to the borrowed destination.
pub(crate) struct SyntaxFakeReader<'a, Tree> {
    /// File tree for this visit.
    out: &'a mut Tree,
}

impl<'a, Tree> From<(&'a SyntaxFake, &'a mut Tree, &'a mut ())> for SyntaxFakeReader<'a, Tree> {
    fn from((SyntaxFake, builder, ()): (&'a SyntaxFake, &'a mut Tree, &'a mut ())) -> Self {
        Self { out: builder }
    }
}

impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let source: &[u8] = request.source.into();
        let at = |index: usize| Offset::from(u32::try_from(index).expect("small fixture"));
        let end = at(source.len());
        let out = &mut *self.out;
        out.enter(Kind::Node(Node::File), at(0));
        match source
            .strip_prefix(b"package ")
            .and_then(|tail| tail.strip_suffix(b"\n"))
        {
            Some(name) => {
                let keyword = b"package".len();
                let start = keyword + 1;
                let stop = start + name.len();
                Output::emit_token(
                    out,
                    Kind::Token(Token::Package),
                    at(0),
                    at(keyword),
                    crate::domain::modfile::types::DecodedToken::Raw,
                );
                Output::emit_token(
                    out,
                    Kind::Extra(Extra::Whitespace),
                    at(keyword),
                    at(start),
                    crate::domain::modfile::types::DecodedToken::Raw,
                );
                out.enter(Kind::Node(Node::Ident), at(start));
                Output::emit_token(
                    out,
                    Kind::Token(Token::Ident),
                    at(start),
                    at(stop),
                    crate::domain::modfile::types::DecodedToken::Raw,
                );
                out.leave(at(stop));
                Output::emit_token(
                    out,
                    Kind::Extra(Extra::Whitespace),
                    at(stop),
                    end,
                    crate::domain::modfile::types::DecodedToken::Raw,
                );
            }
            None if source.is_empty() => {}
            None => {
                Output::emit_token(
                    out,
                    Kind::Extra(Extra::Error),
                    at(0),
                    end,
                    crate::domain::modfile::types::DecodedToken::Raw,
                );
                Output::report(out, "unreadable package".into(), at(0), end);
            }
        }
        out.leave(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
