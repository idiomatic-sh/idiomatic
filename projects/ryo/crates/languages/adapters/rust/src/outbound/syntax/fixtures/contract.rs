//! What every `syntax` adapter must pass: the elements it makes of a source, compared in full with elements written by hand.

use super::super::interface::SyntaxOutboundPort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::OPAQUE_MACROS;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::types::{OpaqueMacros, SyntaxSource};
use ryo_language::{
    Builders as _, BuildersService, ByteSlice, Decoded as _, DecodedService, DecodedText,
    ElementReads as _, ElementReadsService, Elements, ExpansionMarks as _, ExpansionMarksService,
    KindBits, NameText, Offset, Position, PropertyId, ReportText, Symbols, TableBuilder,
};
use std::collections::BTreeMap;

/// Minimal `Output` adapter feeding directly into a `TableBuilder` for port contract tests.
struct TableOutput<'a, 'b> {
    /// Element table builder under test.
    elements: &'a mut TableBuilder<'b>,
    /// Active adopted macro host while replaying expansion arguments.
    host: Option<Position>,
    /// Next preorder element position to be written.
    next: Position,
    /// Recorded macro expansion call sites by element position.
    origins: BTreeMap<Position, Position>,
}

impl TableOutput<'_, '_> {
    /// Records expansion origin for the next element and advances `self.next`.
    fn advance(&mut self) {
        if let Some(host) = self.host {
            let _prev: Option<Position> = self.origins.insert(self.next, host);
        }
        self.next = Position::from(u32::from(self.next).saturating_add(1_u32));
    }
}

impl Output for TableOutput<'_, '_> {
    fn enter(&mut self, kind: KindBits, start: Offset) {
        self.advance();
        BuildersService.enter_node(self.elements, kind, start);
    }

    fn leave(&mut self, end: Offset) {
        BuildersService.leave_node(self.elements, end);
    }

    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        self.advance();
        match decoded {
            Some(value) => BuildersService.decoded_token(self.elements, kind, start, end, value),
            None => BuildersService.token(self.elements, kind, start, end),
        }
    }

    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut crate::outbound::syntax::types::TapeTexts) -> ryo_language::Flag,
    ) {
        let mut scratch = crate::outbound::syntax::types::TapeTexts::default();
        let ok = write(&mut scratch);
        let decoded =
            (ok == ryo_language::Flag::Raised).then_some(NameText::from(scratch.0.as_str()));
        self.token(kind, start, end, decoded);
    }

    fn property(&mut self, key: PropertyId, value: NameText<'_>) {
        BuildersService.node_property(self.elements, key, value);
    }

    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result {
        BuildersService.node_property_fmt(self.elements, key, value)
    }

    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset) {
        BuildersService.diagnose(self.elements, message, start, end);
    }

    fn adopt(&mut self, host: Position) {
        self.host = Some(host);
        ExpansionMarksService.adopt(self.elements, host);
    }

    fn release(&mut self) {
        self.host = None;
        ExpansionMarksService.release(self.elements);
    }
}

/// An element of the table: its kind, and the text it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Want {
    /// Its kind.
    pub(crate) kind: Kind,
    /// The text it spans.
    pub(crate) text: &'static str,
}

/// An element of the table: where it comes from, its kind, and the text it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Made {
    /// Where it comes from.
    pub(crate) origin: ElementSource,
    /// Its kind and the text it spans.
    pub(crate) element: Want,
    /// The text the adapter's library decoded it to stand for, when it did: the value of a string.
    pub(crate) value: Decoding,
}

/// Where an element of the table comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementSource {
    /// The file wrote it.
    File,
    /// The adapter read the arguments of the macro call of this kind again.
    Expansion(Kind),
}

/// What the adapter's library decoded an element to stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decoding {
    /// The element stands for the text it spells.
    Plain,
    /// The library decoded it to this text: the value of a string.
    Decoded(&'static str),
}

/// Which macros the adapter is told are opaque: their arguments are never read again.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Told {
    /// The language's built-in macros whose arguments are never code.
    Language,
    /// The macro the row calls, `println!`.
    Called,
}

/// The macro the rows told `Called` call.
const CALLED: [&str; 1] = ["println"];

/// What a row of the contract is given: Rust source text, and which macros are opaque.
type Input = (&'static str, Told);
/// Every element of the table, in order, with where it comes from.
type Value = &'static [Made];
/// A syntax port refuses nothing: the parser recovers from what it cannot read.
type Failure = ();

/// An element written in the file itself, with no decoded value.
const fn own(kind: Kind, text: &'static str) -> Made {
    Made {
        origin: ElementSource::File,
        element: Want { kind, text },
        value: Decoding::Plain,
    }
}

/// A string token whose value the library decoded.
const fn string(text: &'static str, value: &'static str, origin: ElementSource) -> Made {
    Made {
        origin,
        element: Want {
            kind: Kind::Token(Token::String),
            text,
        },
        value: Decoding::Decoded(value),
    }
}

/// The contract's rows: a name, one case word, an input and the elements expected.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_function_gives_its_elements_in_order"),
        word: Word::Succeeds,
        input: || ("fn main() {}", Told::Language),
        expect: Expect::Value(&[
            own(Kind::Node(Node::SourceFile), "fn main() {}"),
            own(Kind::Node(Node::Fn), "fn main() {}"),
            own(Kind::Token(Token::FnKw), "fn"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::Name), "main"),
            own(Kind::Token(Token::Ident), "main"),
            own(Kind::Node(Node::ParamList), "()"),
            own(Kind::Token(Token::LParen), "("),
            own(Kind::Token(Token::RParen), ")"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::BlockExpr), "{}"),
            own(Kind::Node(Node::StmtList), "{}"),
            own(Kind::Token(Token::LCurly), "{"),
            own(Kind::Token(Token::RCurly), "}"),
        ]),
    },
    Case {
        name: CaseName("a_string_literal_carries_its_decoded_value"),
        word: Word::Succeeds,
        input: || ("const S: &str = \"a\\nb\";", Told::Language),
        expect: Expect::Value(&[
            own(Kind::Node(Node::SourceFile), "const S: &str = \"a\\nb\";"),
            own(Kind::Node(Node::Const), "const S: &str = \"a\\nb\";"),
            own(Kind::Token(Token::ConstKw), "const"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::Name), "S"),
            own(Kind::Token(Token::Ident), "S"),
            own(Kind::Token(Token::Colon), ":"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::RefType), "&str"),
            own(Kind::Token(Token::Amp), "&"),
            own(Kind::Node(Node::PathType), "str"),
            own(Kind::Node(Node::Path), "str"),
            own(Kind::Node(Node::PathSegment), "str"),
            own(Kind::Node(Node::NameRef), "str"),
            own(Kind::Token(Token::Ident), "str"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Token(Token::Eq), "="),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::Literal), "\"a\\nb\""),
            string("\"a\\nb\"", "a\nb", ElementSource::File),
            own(Kind::Token(Token::Semicolon), ";"),
        ]),
    },
    Case {
        name: CaseName("an_opaque_macro_does_not_reparse_its_arguments"),
        word: Word::Succeeds,
        input: || ("println!(\"hi\");", Told::Called),
        expect: Expect::Value(&[
            own(Kind::Node(Node::SourceFile), "println!(\"hi\");"),
            own(Kind::Node(Node::MacroCall), "println!(\"hi\");"),
            own(Kind::Node(Node::Path), "println"),
            own(Kind::Node(Node::PathSegment), "println"),
            own(Kind::Node(Node::NameRef), "println"),
            own(Kind::Token(Token::Ident), "println"),
            own(Kind::Token(Token::Bang), "!"),
            own(Kind::Node(Node::TokenTree), "(\"hi\")"),
            own(Kind::Token(Token::LParen), "("),
            string("\"hi\"", "hi", ElementSource::File),
            own(Kind::Token(Token::RParen), ")"),
            own(Kind::Token(Token::Semicolon), ";"),
        ]),
    },
];

/// Every element `adapter` writes for `source`, in order, with its origin and decoded value.
#[must_use = "collects every element produced by a syntax adapter for test comparison"]
pub(crate) fn made_by(adapter: &impl SyntaxOutboundPort, source: &str) -> Vec<Made> {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let bytes = ByteSlice::from(source.as_bytes());
    let origins = {
        let mut builder = BuildersService.table_builder(&mut elements, &mut symbols, bytes);
        let mut out = TableOutput {
            elements: &mut builder,
            host: None,
            next: Position::from(0_u32),
            origins: BTreeMap::new(),
        };
        let result = adapter.read(SyntaxSource(source.as_bytes()), &mut out);
        assert_eq!(result, Ok(()));
        out.origins
    };
    let end = u32::from(ElementReadsService.end_of(&elements));
    (0_u32..end)
        .map(|raw| {
            let at = Position::from(raw);
            let start = usize::try_from(u32::from(ElementReadsService.start_at(&elements, at)))
                .unwrap_or(source.len());
            let finish = usize::try_from(u32::from(ElementReadsService.end_at(&elements, at)))
                .unwrap_or(source.len());
            let slice = source.get(start..finish).unwrap_or_default();
            let origin = match origins.get(&at).copied() {
                Some(host) => {
                    ElementSource::Expansion(kind_of(ElementReadsService.kind_at(&elements, host)))
                }
                None => ElementSource::File,
            };
            let value = match DecodedService.decoded_at(&elements, at) {
                DecodedText::Text(decoded) => {
                    Decoding::Decoded(Box::leak(<&str>::from(decoded).to_owned().into_boxed_str()))
                }
                DecodedText::Unrecorded | DecodedText::NotUtf8 => Decoding::Plain,
            };
            Made {
                origin,
                element: Want {
                    kind: kind_of(ElementReadsService.kind_at(&elements, at)),
                    text: Box::leak(slice.to_owned().into_boxed_str()),
                },
                value,
            }
        })
        .collect()
}

/// Runs the syntax port contract against an adapter constructed by `make`.
pub(crate) fn check<A>(make: impl Fn(OpaqueMacros<'static>) -> A)
where
    A: SyntaxOutboundPort,
{
    run(CASES, Word::Succeeds, |(source, told)| {
        let opaque = match told {
            Told::Language => OpaqueMacros(&OPAQUE_MACROS),
            Told::Called => OpaqueMacros(&CALLED),
        };
        let adapter = make(opaque);
        ryo_replay::report::contract_subject(module_path!(), &adapter);
        let built = made_by(&adapter, source);
        let _words: ryo_language::SourceWords = adapter.source_words();
        Ok(&*Box::leak(built.into_boxed_slice()))
    });
}

#[cfg(test)]
#[path = "contract_test.rs"]
mod tests;
