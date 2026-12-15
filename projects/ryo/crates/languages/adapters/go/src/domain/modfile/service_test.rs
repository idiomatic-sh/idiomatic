//! Tests for `ModfileService`.

use super::interface::ModfileServicePort;

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::syntax::interface::Output as _;
use crate::domain::syntax::types::{Kind, kinds};
use ryo_language::{ByteSlice, Count, NameText, Offset, Position, TokenText, TreeText as _};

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
    let mut table = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let builder = ryo_language::TreeRead::writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut *builder,
    };
    super::factory::new(crate::fixtures::contract::QuietKit)
        .read(ByteSlice::from(source.as_bytes()), &mut out);
    let built = ryo_language::TreeRead::finished(builder).as_ref();
    (
        usize::from(ryo_language::FileSummary::from(built).nodes),
        usize::from(ryo_language::FileSummary::from(built).errors),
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

impl crate::domain::syntax::interface::Output for Vec<Event> {
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.push(Event::Enter(kind, start));
    }
    fn token(&mut self, kind: Kind, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        self.push(Event::Token(
            kind,
            start,
            end,
            decoded.map(|name| <&str>::from(name).to_owned()),
        ));
    }
    fn leave(&mut self, end: Offset) {
        self.push(Event::Leave(end));
    }
    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.push(Event::Error(<&str>::from(message).to_owned(), start, end));
    }
}

/// A one-word manifest still has a complete file and line.
fn check(service: &impl ModfileServicePort) {
    let mut output = Vec::new();
    let start = Offset::from(0_u32);
    let end = Offset::from(6_u32);
    let expected = vec![
        Event::Enter(Kind::Extra(Extra::ModFile), start),
        Event::Enter(Kind::Extra(Extra::ModLine), start),
        Event::Token(Kind::Extra(Extra::ModWord), start, end, None),
        Event::Leave(end),
        Event::Leave(end),
    ];
    assert_ne!(output, expected);
    service.read(ByteSlice::from(b"module".as_slice()), &mut output);
    assert_eq!(output, expected);
}

#[test]
fn succeeds() {
    check(&super::factory::new(crate::fixtures::contract::QuietKit));

    run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    let mut table = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let builder = ryo_language::TreeRead::writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut *builder,
    };
    let word = Kind::Extra(Extra::ModWord);
    out.enter(Kind::Extra(Extra::ModFile), Offset::from(0_u32));
    out.token(word, Offset::from(0_u32), Offset::from(6_u32), None);
    out.token(
        word,
        Offset::from(6_u32),
        Offset::from(12_u32),
        Some(NameText::from("path")),
    );
    out.leave(Offset::from(12_u32));
    let built = ryo_language::TreeRead::finished(builder);
    assert_eq!(
        built.decoded_of(Position::from(1_u32)),
        TokenText::AsWritten
    );
    assert_eq!(
        built.decoded_of(Position::from(2_u32)),
        TokenText::Decoded(NameText::from("path"))
    );
}
