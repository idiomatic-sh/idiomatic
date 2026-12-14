//! A fixture parser for the shared syntax examples.

use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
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
        use crate::domain::extras::types::Extra;
        use crate::domain::file_view::types::TextSlice;
        use ryo_language::{ByteSpan, Count};
        let state = &mut self.scratch.decodings;
        state.places.clear();
        state.text.0.clear();
        let source: &[u8] = request.source.into();
        let start = Offset::from(0_u32);
        let end = Offset::from(u32::try_from(source.len()).expect("small fixture"));
        let none = field_bits(Field::None);
        let builder = &mut *self.builder;
        builder.enter_node(kind_bits(Kind::Node(Node::Toml)), none, start);
        let assignment = std::str::from_utf8(source).ok().and_then(|text| {
            let (left, right) = text.split_once('=')?;
            let key = left.trim_end();
            if key.is_empty() {
                return None;
            }
            let value = right.trim();
            let decoded = value
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'));
            let kind = if decoded.is_some() {
                Token::BasicString
            } else if value.parse::<i64>().is_ok() {
                Token::Integer
            } else {
                return None;
            };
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
                builder.enter_node(kind_bits(Kind::Node(Node::Keyval)), none, start);
                builder.enter_node(
                    kind_bits(Kind::Node(Node::Key)),
                    field_bits(Field::Key),
                    start,
                );
                builder.token(
                    kind_bits(Kind::Token(Token::UnquotedKey)),
                    field_bits(Field::SimpleKey),
                    start,
                    key_end,
                );
                builder.leave_node(key_end);
                if key_end < equals {
                    builder.token(kind_bits(Kind::Token(Token::Ws)), none, key_end, equals);
                }
                builder.token(
                    kind_bits(Kind::Token(Token::KeyvalSep)),
                    none,
                    equals,
                    after,
                );
                if after < from {
                    builder.token(kind_bits(Kind::Token(Token::Ws)), none, after, from);
                }
                builder.token(
                    kind_bits(Kind::Token(kind)),
                    field_bits(Field::Val),
                    from,
                    to,
                );
                builder.leave_node(to);
                if to < end {
                    builder.token(kind_bits(Kind::Token(Token::Newline)), none, to, end);
                }
                if let Some(decoded) = decoded {
                    state.text.0.push_str(decoded);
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
                builder.token(kind_bits(Kind::Extra(Extra::Error)), none, start, end);
                acceptance = SyntaxAcceptance::Rejected;
            }
        }
        builder.leave_node(end);
        if acceptance == SyntaxAcceptance::Rejected {
            builder.diagnose(start, end, "expected a fixture assignment".into());
        }
        builder.set_syntax_acceptance(acceptance);
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
