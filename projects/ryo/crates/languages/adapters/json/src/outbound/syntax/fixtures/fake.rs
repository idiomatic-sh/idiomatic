//! A fixture parser for the shared syntax examples.

use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{FileTreeWriter, Instruments, Offset, SyntaxAcceptance, TreeWrite as _};

/// Select the fixture parser in place of the library parser.
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Select an independent parser for the contract tests.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxOutboundPort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = SyntaxFakeReader<'a, 'tree, I>;
}

/// A fixture parser writing one document to the supplied tree.
pub(crate) struct SyntaxFakeReader<'a, 'tree, I> {
    /// The output tree for this visit.
    builder: &'a mut FileTreeWriter<'tree, I>,
    /// Writable storage for this file.
    scratch: &'a mut ParserScratch,
}

impl<'a, 'tree, I> SyntaxFakeReader<'a, 'tree, I> {
    /// Retain the writer for one visit.
    pub(crate) const fn new(
        builder: &'a mut FileTreeWriter<'tree, I>,
        scratch: &'a mut ParserScratch,
    ) -> Self {
        Self { builder, scratch }
    }
}

impl<'a, 'tree, I>
    From<(
        &'a SyntaxFake,
        &'a mut FileTreeWriter<'tree, I>,
        &'a mut ParserScratch,
    )> for SyntaxFakeReader<'a, 'tree, I>
{
    fn from(
        (SyntaxFake, builder, scratch): (
            &'a SyntaxFake,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self::new(builder, scratch)
    }
}

impl<I: Instruments> SyntaxReadServicePort for SyntaxFakeReader<'_, '_, I> {
    fn read(
        &mut self,
        request: &ryo_language::WalkRequest<'_>,
    ) -> Result<(), ryo_language::WalkError> {
        use crate::domain::file_view::types::{ByteBounds, TextSliceBounds};
        use ryo_language::Count;
        let model = &mut *self.scratch;
        model.open.clear();
        model.decodings.places.clear();
        model.decodings.text.0.clear();
        let text: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(text.len()).expect("small fixture"));
        let start = Offset::from(0_u32);
        self.builder
            .enter_node(Kind::Node(Node::JsonText).into(), Field::None.into(), start);
        // A scalar parser independent of the production library. Nested documents
        // need only an outer node for the structural cases.
        let value = serde_json::from_slice::<serde_json::Value>(text);
        let kind = match &value {
            Ok(serde_json::Value::Null) => Kind::Token(Token::Null),
            Ok(serde_json::Value::Bool(true)) => Kind::Token(Token::True),
            Ok(serde_json::Value::Bool(false)) => Kind::Token(Token::False),
            Ok(serde_json::Value::Number(_)) => Kind::Token(Token::Number),
            Ok(serde_json::Value::String(decoded)) => {
                model.decodings.text.0.push_str(decoded);
                let _previous = model.decodings.places.insert(
                    ByteBounds { start, end },
                    TextSliceBounds {
                        from: Count::from(0_usize),
                        to: Count::from(decoded.len()),
                    },
                );
                Kind::Token(Token::String)
            }
            Ok(serde_json::Value::Array(_)) => Kind::Node(Node::Array),
            Ok(serde_json::Value::Object(_)) => Kind::Node(Node::Object),
            Err(_) => match text.first() {
                Some(b']') => Kind::Token(Token::EndArray),
                Some(b'}') => Kind::Token(Token::EndObject),
                _ => Kind::Extra(crate::domain::extras::types::Extra::Error),
            },
        };
        let field = if value.is_ok() {
            Field::Value
        } else {
            Field::None
        };
        if matches!(kind, Kind::Node(_)) {
            self.builder.enter_node(kind.into(), field.into(), start);
            self.builder.leave_node(end);
        } else {
            self.builder.token(kind.into(), field.into(), start, end);
        }
        self.builder.leave_node(end);
        if let Err(error) = value {
            self.builder
                .diagnose(start, end, error.to_string().as_str().into());
            self.builder
                .set_syntax_acceptance(SyntaxAcceptance::Rejected);
        } else {
            self.builder
                .set_syntax_acceptance(SyntaxAcceptance::Accepted);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
