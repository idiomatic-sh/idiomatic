//! A fixture parser for the shared syntax examples.
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{ParserScratch, TextSlice};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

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

/// This fixture covers plain quoted strings and decimal integers in the contract.
fn fixture_value(value: &str) -> Option<(Token, String)> {
    if let Some(inner) = value
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
    {
        return (!inner.contains(['"', '\\'])).then_some((Token::BasicString, inner.to_owned()));
    }
    value
        .parse::<i64>()
        .ok()
        .map(|number| (Token::Integer, number.to_string()))
}

impl<Tree: TreeRead> BoundSyntaxServicePort for SyntaxFakeReader<'_, Tree> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let state = &mut self.scratch.decodings;
        state.places.clear();
        state.text.0.clear();
        let source: &[u8] = request.source.into();
        let start = Offset::from(0_u32);
        let end = Offset::from(u32::try_from(source.len()).expect("small fixture"));
        let token_kind = |token| syntax_types::kind_bits(Kind::Token(token));
        let none = FieldCode::from(Field::None);
        let builder = &mut *self.builder;
        builder.enter_node(syntax_types::kind_bits(Kind::Node(Node::Toml)), none, start);
        let assignment = std::str::from_utf8(source).ok().and_then(|text| {
            let (left, right) = text.split_once('=')?;
            let key = left.trim_end();
            if key.is_empty() {
                return None;
            }
            let (kind, decoded) = fixture_value(right.trim())?;
            Some((text, left, right, key, kind, decoded))
        });
        let mut acceptance = SyntaxAcceptance::Accepted;
        match assignment {
            None if source.is_empty() => {}
            Some((text, left, right, key, kind, decoded)) => {
                let key_end = Offset::from(u32::try_from(key.len()).expect("short key"));
                let equals = Offset::from(u32::try_from(left.len()).expect("short key"));
                let after = Offset::from(u32::from(equals) + 1);
                let from = Offset::from(
                    u32::try_from(text.len() - right.trim_start().len()).expect("short prefix"),
                );
                let to = Offset::from(u32::try_from(text.trim_end().len()).expect("short file"));
                builder.enter_node(
                    syntax_types::kind_bits(Kind::Node(Node::Keyval)),
                    none,
                    start,
                );
                builder.enter_node(
                    syntax_types::kind_bits(Kind::Node(Node::Key)),
                    FieldCode::from(Field::Key),
                    start,
                );
                builder.token(
                    token_kind(Token::UnquotedKey),
                    FieldCode::from(Field::SimpleKey),
                    start,
                    key_end,
                );
                builder.leave_node(key_end);
                if key_end < equals {
                    builder.token(token_kind(Token::Ws), none, key_end, equals);
                }
                builder.token(token_kind(Token::KeyvalSep), none, equals, after);
                if after < from {
                    builder.token(token_kind(Token::Ws), none, after, from);
                }
                builder.token(token_kind(kind), FieldCode::from(Field::Val), from, to);
                builder.leave_node(to);
                if to < end {
                    builder.token(token_kind(Token::Newline), none, to, end);
                }
                {
                    state.text.0.push_str(&decoded);
                    let _previous = state.places.insert(
                        ByteSpan {
                            start: from,
                            end: to,
                        },
                        TextSlice {
                            start: Count::from(0_usize),
                            end: Count::from(decoded.len()),
                        },
                    );
                }
            }
            None => {
                builder.token(
                    syntax_types::kind_bits(Kind::Extra(Extra::Error)),
                    none,
                    start,
                    end,
                );
                acceptance = SyntaxAcceptance::Rejected;
            }
        }
        builder.leave_node(end);
        if acceptance == SyntaxAcceptance::Rejected {
            let message = if std::str::from_utf8(source).is_ok() {
                "expected a fixture assignment"
            } else {
                "invalid UTF-8"
            };
            builder.diagnose(start, end, message.into());
        }
        builder.set_syntax_acceptance(acceptance);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
