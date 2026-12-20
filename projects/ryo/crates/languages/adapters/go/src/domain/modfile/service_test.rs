//! Tests for `ModfileService`.

use super::interface::ModfileServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::modfile::interface::TreeOutputServicePort as Output;
use crate::domain::modfile::interface::{ModuleReadServicePort as _, TreeOutputServicePort};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FileSummary;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TokenText;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
type Input = &'static str;
type Value = (usize, usize);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reads_module_and_require_block_without_diagnostics"),
        word: Word::Succeeds,
        input: || "module example.com/app\n\nrequire (\n\texample.com/a v1.0.0\n)\n",
        expect: Expect::Value((4, 0)),
    },
    Case {
        name: CaseName("unclosed_require_block_emits_one_diagnostic"),
        word: Word::Succeeds,
        input: || "module example.com/app\nrequire (\n\texample.com/a v1.0.0\n",
        expect: Expect::Value((4, 1)),
    },
];

fn subject(source: Input) -> Value {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    read(
        &super::factory::new(QuietKit),
        out,
        ByteSlice::from(source.as_bytes()),
    );
    let built = TreeRead::finished(builder).as_ref();
    (
        usize::from(FileSummary::from(built).nodes),
        usize::from(FileSummary::from(built).errors),
    )
}

/// Ordered manifest events independent of the numbered-tree writer.
#[derive(Debug, PartialEq)]
enum Event {
    /// Open one node.
    Enter(Kind, Offset),
    /// Raw token and optional decoded spelling.
    Token(Kind, Offset, Offset, Option<String>),
    /// Close one node.
    Leave(Offset),
    /// Report a parser error.
    Error(String, Offset, Offset),
}

struct Capture(Vec<Event>);
impl Output for Capture {
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.0.push(Event::Enter(kind, start));
    }
    fn emit_token(
        &mut self,
        kind: Kind,
        start: Offset,
        end: Offset,
        decoded: super::types::DecodedToken<'_>,
    ) {
        self.0.push(Event::Token(
            kind,
            start,
            end,
            Option::<NameText<'_>>::from(decoded).map(|name| <&str>::from(name).to_owned()),
        ));
    }
    fn leave(&mut self, end: Offset) {
        self.0.push(Event::Leave(end));
    }
    fn report(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.0
            .push(Event::Error(<&str>::from(message).to_owned(), start, end));
    }
}

/// A one-word manifest still has a complete file and line.
fn check(service: &impl ModfileServicePort) {
    let mut output = Capture(Vec::new());
    let start = Offset::from(0_u32);
    let end = Offset::from(6_u32);
    let expected = vec![
        Event::Enter(Kind::Extra(Extra::ModFile), start),
        Event::Enter(Kind::Extra(Extra::ModLine), start),
        Event::Token(Kind::Extra(Extra::ModWord), start, end, None),
        Event::Leave(end),
        Event::Leave(end),
    ];
    assert_ne!(output.0, expected);
    read(service, &mut output, ByteSlice::from(b"module".as_slice()));
    assert_eq!(output.0, expected);
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));

    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(syntax_types::kinds().count()));
    let out = &mut *builder;
    let word = Kind::Extra(Extra::ModWord);
    out.enter(Kind::Extra(Extra::ModFile), Offset::from(0_u32));
    Output::emit_token(
        out,
        word,
        Offset::from(0_u32),
        Offset::from(6_u32),
        super::types::DecodedToken::Raw,
    );
    Output::emit_token(
        out,
        word,
        Offset::from(6_u32),
        Offset::from(12_u32),
        super::types::DecodedToken::Decoded(NameText::from("path")),
    );
    out.leave(Offset::from(12_u32));
    let built = TreeRead::finished(builder);
    assert_eq!(
        built.decoded_of(Position::from(1_u32)),
        TokenText::AsWritten
    );
    assert_eq!(
        built.decoded_of(Position::from(2_u32)),
        TokenText::Decoded(NameText::from("path"))
    );
}

fn read<S>(service: &S, out: &mut impl TreeOutputServicePort, source: ByteSlice<'_>)
where
    S: ModfileServicePort,
{
    S::Reader::from((service, out)).read(source);
}
