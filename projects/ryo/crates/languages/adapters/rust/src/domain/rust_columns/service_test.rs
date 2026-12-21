//! File columns preserve mixed order and the distinction between spelling and value.
use super::interface::RustColumnsServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::RustTree;
use crate::domain::spelling::types::RustSpelling;
use crate::domain::syntax::types::{DecodedLiteral, LiteralBuffer};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::script;
use ryo_language::author::types::ByteSlice;
use ryo_language::{ElementForm, FileId, Position};
use ryo_replay::PointProbe;

type Input = ();
type Value = [u32; 3];
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("mixed_siblings_keep_their_source_order"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value([2, 1, 4]),
}];

fn check(reader: &impl RustColumnsServicePort) -> Value {
    let piece =
        crate::scripted_tree!(ArgList{LParen("("),Literal{String("\"a\\nb\"")},RParen(")")});
    let (tree, _, source) = script::table_of(&piece);
    let file = tree.as_ref();
    let literal = Position::from(1);
    let token = Position::from(3);
    assert_ne!(reader.first_token(file, literal), RustSpelling::Missing);
    assert_eq!(reader.form(file, literal), ElementForm::Node);
    assert_eq!(reader.form(file, token), ElementForm::Token);
    assert_eq!(reader.parent_at(file, token), literal);
    assert_eq!(u32::from(reader.start_at(file, token)), 1);
    assert_eq!(u32::from(reader.end_at(file, token)), 7);
    let input = RustTree {
        elements: file,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0),
    };
    assert!(matches!(
        reader.decoded(
            input.elements,
            input.source,
            token,
            &mut LiteralBuffer::default()
        ),
        DecodedLiteral::Value(value) if value.0.as_ref() == "a\nb"
    ));
    reader
        .children(file, Position::from(0))
        .map(u32::from)
        .collect::<Vec<_>>()
        .try_into()
        .expect("three children")
}

fn subject((): Input) -> Value {
    let reader = crate::fixtures::contracts::columns(QuietKit);
    check(&reader)
}

#[test]
fn succeeds() {
    let name = "ryo_rust::domain::rust_columns::service::RustColumnsService.first_token";
    let probe = PointProbe::new(name);
    let reader = crate::fixtures::contracts::columns(probe.worker().at_point(name));
    probe
        .verify_once(|| {
            let _checked = check(&reader);
        })
        .expect("one measured operation");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
