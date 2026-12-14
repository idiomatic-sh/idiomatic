//! A fixture parser for the shared syntax examples.

use super::super::{SyntaxFactoryServicePort, SyntaxOutboundPort};
use crate::domain::file_view::types::JsonScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{FileTreeWriter, Instruments, Offset, SyntaxAcceptance, TreeWrite as _};

/// Select the fixture parser in place of the library parser.
pub(crate) struct FakeFactory;

impl<I: Instruments> SyntaxFactoryServicePort<I> for FakeFactory {
    type Reader<'a, 'tree: 'a> = SyntaxFake<'a, 'tree, I>;
}

/// A fixture parser writing one document to the supplied tree.
pub(crate) struct SyntaxFake<'a, 'tree, I> {
    /// The output tree for this visit.
    builder: &'a mut FileTreeWriter<'tree, I>,
}

impl<'a, 'tree, I> SyntaxFake<'a, 'tree, I> {
    /// Retain the writer for one visit.
    pub(crate) const fn new(builder: &'a mut FileTreeWriter<'tree, I>) -> Self {
        Self { builder }
    }
}

impl<'a, 'tree, I> From<(&'a FakeFactory, &'a mut FileTreeWriter<'tree, I>)>
    for SyntaxFake<'a, 'tree, I>
{
    fn from((FakeFactory, builder): (&'a FakeFactory, &'a mut FileTreeWriter<'tree, I>)) -> Self {
        Self::new(builder)
    }
}

impl<I: Instruments> SyntaxOutboundPort for SyntaxFake<'_, '_, I> {
    type Model = JsonScratch;
    fn read(&mut self, request: &ryo_language::WalkRequest<'_>, model: &mut Self::Model) {
        model.open.clear();
        let text: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(text.len()).expect("small fixture"));
        let start = Offset::from(0_u32);
        self.builder
            .enter_node(Kind::Node(Node::JsonText).into(), Field::None.into(), start);
        let (kind, field) = match text {
            b"null" => (Token::Null, Field::Value),
            b"]" => (Token::EndArray, Field::None),
            _ => (Token::Ws, Field::None),
        };
        self.builder
            .token(Kind::Token(kind).into(), field.into(), start, end);
        self.builder.leave_node(end);
        if kind == Token::EndArray {
            self.builder
                .diagnose(start, end, "unexpected closing bracket".into());
            self.builder
                .set_syntax_acceptance(SyntaxAcceptance::Rejected);
        } else {
            self.builder
                .set_syntax_acceptance(SyntaxAcceptance::Accepted);
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
