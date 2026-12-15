//! The `syntax` service's cases.

use super::types::Kind;
use super::types::{Field, kind_bits, kind_name, kind_of, kinds};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, NameText, NodeId, Offset, Position, TreeWrite as _,
};
use strum::IntoEnumIterator as _;

/// Nothing: the service is asked about every kind.
type Input = ();
/// Whether every kind's number names it again, and how many kinds there are.
type Value = (bool, usize);
/// Infallible unit test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((true, 34)),
}];

/// Checks kind and field round-trip numbering and non-empty names.
fn subject((): Input) -> Value {
    let round = kinds()
        .all(|kind| kind_of(kind_bits(kind)) == kind && !<&str>::from(kind_name(kind)).is_empty());
    let fields_ok = Field::iter().enumerate().all(|(idx, field)| {
        usize::from(u16::from(FieldCode::from(field))) == idx
            && !<&str>::from(NameText::from(field)).is_empty()
    });
    (round && fields_ok, kinds().count())
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let builder = ryo_language::TreeRead::writer(&mut tree, Count::from(34_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(kind_bits(Kind::Node(Node::Stylesheet)), field, start);
    builder.token(kind_bits(Kind::Token(Token::Ident)), field, start, end);
    builder.leave_node(end);
    let table = ryo_language::TreeRead::finished(builder).as_ref();
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    let text = ByteSlice::from(b"blue".as_slice());
    let short = ByteSlice::from(b"blu".as_slice());
    assert_eq!(
        service.node(FileId::from(2_u32), token),
        NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(service.kind(table, root), NameText::from("stylesheet"));
    let name = "ryo_css::domain::syntax::service::SyntaxService.token_text";
    let point = ryo_replay::PointProbe::new(name);
    let reader = super::factory::new(
        point.worker().at_point(name),
        ryo_language::CellsService,
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
            point.worker().at_point(name),
        ))
        .clone(),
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
    let expected = include_str!("../../../tests/fixtures/vocabulary/expected.txt")
        .lines()
        .map(NameText::from)
        .collect::<Vec<_>>();
    let vocabulary = ryo_language::WalkVocabulary {
        kinds: ryo_language::WalkKinds(expected),
        fields: ryo_language::FieldNames(
            ["none", "name", "value", "important"]
                .map(NameText::from)
                .to_vec(),
        ),
        fixed: ryo_language::FixedNames(Vec::new()),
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
    ));
    for name in [
        "ryo_css::domain::syntax::service::kind_names",
        "ryo_css::domain::syntax::service::SyntaxService.node",
        "ryo_css::domain::syntax::service::SyntaxService.kind",
    ] {
        let point = ryo_replay::PointProbe::new(name);
        point
            .verify_once(|| {
                check(&super::factory::new(
                    point.worker().at_point(name),
                    ryo_language::CellsService,
                    ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                        point.worker().at_point(name),
                    ))
                    .clone(),
                ));
            })
            .expect("one worker measurement for the selected operation");
    }
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
