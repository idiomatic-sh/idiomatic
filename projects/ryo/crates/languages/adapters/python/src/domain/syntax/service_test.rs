//! Unit tests for `domain::syntax`: kind bit round-tripping and unique kind names.

use super::service::category_of;
use super::types::{kind_bits, kind_name, kind_of, kinds};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Category;
use crate::domain::syntax::types::Kind;
use crate::domain::{nodes::types::Node, tokens::types::Token};
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, NameText, NodeId, Offset, Position, TreeWrite as _,
};
use std::collections::BTreeSet;

/// Test question for the `syntax` domain service.
type Input = ();
/// Empty diagnostic string on pass.
type Value = String;
/// Infallible test subject.
type Failure = ();

/// Case rows verifying every syntax kind round-trips its bits and has a unique non-empty name.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("every_syntax_kind_round_trips_bits_and_has_unique_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(String::new()),
}];

/// Checks every syntax kind's bit round-trip and name uniqueness.
fn subject(_input: Input) -> Value {
    let mut seen_names = BTreeSet::new();
    let mut seen_bits = BTreeSet::new();
    for kind in kinds() {
        let bits = kind_bits(kind);
        if kind_of(bits) != kind {
            return format!("kind {kind:?} did not round-trip bits {bits:?}");
        }
        let name = <&str>::from(kind_name(kind));
        if name.is_empty() {
            return format!("kind {kind:?} had empty name");
        }
        if !seen_names.insert(name) {
            return format!("duplicate kind name `{name}`");
        }
        if !seen_bits.insert(u16::from(bits)) {
            return format!("duplicate kind bits for {kind:?}");
        }
        if matches!(kind, Kind::Token(_) | Kind::Extra(_)) && category_of(kind) != Category::Other {
            return format!("non-node kind {kind:?} had non-Other category");
        }
    }
    if seen_names.is_empty() {
        return "syntax must declare at least one kind".to_owned();
    }
    String::new()
}

/// Select a distinct vocabulary to prove forwarding.
const fn fixed() -> crate::types::FixedCatalog {
    crate::types::FixedCatalog {
        concepts: &[&[NameText("fixture"), NameText(""), NameText("fixture")]],
        builtins: &[],
        catalogs: &[],
    }
}

/// Check the selected grammar against the independent provider corpus.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let builder = ryo_language::TreeRead::writer(&mut tree, Count::from(19_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(kind_bits(Kind::Node(Node::Module)), field, start);
    builder.token(kind_bits(Kind::Token(Token::Name)), field, start, end);
    builder.leave_node(end);
    let table = ryo_language::TreeRead::finished(builder).as_ref();
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    let text = ByteSlice::from(b"name".as_slice());
    let short = ByteSlice::from(b"nam".as_slice());
    assert_eq!(
        service.node(FileId::from(2_u32), token),
        NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(service.kind(table, root), NameText::from("module"));
    let name = "ryo_python::domain::syntax::service::SyntaxService.token_text";
    let point = ryo_replay::PointProbe::new(name);
    let reader = super::factory::new(
        point.worker().at_point(name),
        ryo_language::CellsService,
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
            point.worker().at_point(name),
        ))
        .clone(),
        crate::domain::labels::factory::new(point.worker().at_point(name)),
        fixed(),
    );
    let actual = point
        .verify_once(|| reader.token_text(table, text, token))
        .expect("one worker token read");
    assert_eq!(actual, text);
    assert!(std::ptr::eq(<&[u8]>::from(actual), <&[u8]>::from(text)));
    assert_eq!(service.token_text(table, text, token), text);
    assert_eq!(service.token_text(table, text, root), ByteSlice::default());
    assert_eq!(
        service.token_text(table, short, token),
        ByteSlice::default()
    );
    let vocabulary = ryo_language::WalkVocabulary {
        kinds: ryo_language::WalkKinds(
            include_str!("../../../tests/fixtures/vocabulary/expected.txt")
                .lines()
                .map(NameText::from)
                .collect(),
        ),
        fields: ryo_language::FieldNames(
            include_str!("../../../tests/fixtures/field_names/expected.txt")
                .lines()
                .map(NameText::from)
                .collect(),
        ),
        fixed: ryo_language::FixedNames(vec![NameText::from("fixture")]),
    };
    assert_eq!(service.vocabulary(), vocabulary);
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::CellsService,
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        ))
        .clone(),
        crate::domain::labels::factory::new(crate::fixtures::contract::QuietKit),
        fixed(),
    ));

    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
