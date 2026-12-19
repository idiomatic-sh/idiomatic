//! A fixture parser for the shared syntax examples.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{ByteBounds, ParserScratch, TextSliceBounds};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use serde_json::Value;

/// Select the fixture parser in place of the library parser.
pub(crate) struct SyntaxFake;

impl SyntaxFake {
    /// Select an independent parser for the contract tests.
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl<I: Instruments> SyntaxReadServicePort<I> for SyntaxFake {
    type Scratch = ParserScratch;
    fn scratch(&self) -> Self::Scratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = SyntaxFakeReader<'a, Tree>;
}

/// A fixture parser writing one document to the supplied tree.
pub(crate) struct SyntaxFakeReader<'a, Tree> {
    /// The output tree for this visit.
    builder: &'a mut Tree,
    /// Writable storage for this file.
    scratch: &'a mut ParserScratch,
}

impl<'a, Tree> SyntaxFakeReader<'a, Tree> {
    /// Retain the writer for one visit.
    pub(crate) const fn new(builder: &'a mut Tree, scratch: &'a mut ParserScratch) -> Self {
        Self { builder, scratch }
    }
}

impl<'a, Tree> From<(&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch)>
    for SyntaxFakeReader<'a, Tree>
{
    fn from(
        (SyntaxFake, builder, scratch): (&'a SyntaxFake, &'a mut Tree, &'a mut ParserScratch),
    ) -> Self {
        Self::new(builder, scratch)
    }
}

impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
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
        let value = serde_json::from_slice::<Value>(text);
        let kind = match &value {
            Ok(Value::Null) => Kind::Token(Token::Null),
            Ok(Value::Bool(true)) => Kind::Token(Token::True),
            Ok(Value::Bool(false)) => Kind::Token(Token::False),
            Ok(Value::Number(_)) => Kind::Token(Token::Number),
            Ok(Value::String(decoded)) => {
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
            Ok(Value::Array(_)) => Kind::Node(Node::Array),
            Ok(Value::Object(_)) => Kind::Node(Node::Object),
            Err(_) => match text.first() {
                Some(b']') => Kind::Token(Token::EndArray),
                Some(b'}') => Kind::Token(Token::EndObject),
                _ => Kind::Extra(Extra::Error),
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
