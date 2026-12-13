//! Tests for `ModfileService`.

use super::interface::Modfile as _;
use super::service::ModfileService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::Output as _;
use crate::domain::file_view::types::GoTreeWriter;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSlice, Count, NameText, Offset, Position, TokenText, TreeRead as _, TreeText as _,
    finished, writer,
};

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
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    ModfileService::new(crate::fixtures::contract::QuietKit)
        .read(ByteSlice::from(source.as_bytes()), &mut out);
    let built = finished(&mut builder);
    (
        usize::from(built.node_count()),
        usize::from(built.syntax_error_count()),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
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
    let built = finished(&mut builder);
    assert_eq!(
        built.decoded_of(Position::from(1_u32)),
        TokenText::AsWritten
    );
    assert_eq!(
        built.decoded_of(Position::from(2_u32)),
        TokenText::Decoded(NameText::from("path"))
    );
}
