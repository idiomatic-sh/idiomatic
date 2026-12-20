//! A fixture parser for a package clause and unreadable input.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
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
        out.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::File)),
            FieldCode::from(0_u16),
            at(0),
        );
        match source
            .strip_prefix(b"package ")
            .and_then(|tail| tail.strip_suffix(b"\n"))
        {
            Some(name) => {
                let keyword = b"package".len();
                let start = keyword + 1;
                let stop = start + name.len();
                out.token(
                    syntax_types::kind_bits(Kind::Token(Token::Package)),
                    FieldCode::from(0_u16),
                    at(0),
                    at(keyword),
                );
                out.token(
                    syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
                    FieldCode::from(0_u16),
                    at(keyword),
                    at(start),
                );
                out.enter_node(
                    syntax_types::kind_bits(Kind::Node(Node::Ident)),
                    FieldCode::from(0_u16),
                    at(start),
                );
                out.token(
                    syntax_types::kind_bits(Kind::Token(Token::Ident)),
                    FieldCode::from(0_u16),
                    at(start),
                    at(stop),
                );
                out.leave_node(at(stop));
                out.token(
                    syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
                    FieldCode::from(0_u16),
                    at(stop),
                    end,
                );
            }
            None if source.is_empty() => {}
            None => {
                out.token(
                    syntax_types::kind_bits(Kind::Extra(Extra::Error)),
                    FieldCode::from(0_u16),
                    at(0),
                    end,
                );
                out.diagnose(at(0), end, "unreadable package".into());
            }
        }
        out.leave_node(end);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
