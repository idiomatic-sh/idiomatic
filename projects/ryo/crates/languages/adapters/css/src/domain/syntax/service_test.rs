//! The `syntax` service's cases.
use super::types;
use super::types::{Field, Kind};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::WalkKinds;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_replay::PointProbe;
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
    let round = types::kinds().all(|kind| {
        types::kind_of(types::kind_bits(kind)) == kind
            && !<&str>::from(types::kind_name(kind)).is_empty()
    });
    let fields_ok = Field::iter().enumerate().all(|(idx, field)| {
        usize::from(u16::from(FieldCode::from(field))) == idx
            && !<&str>::from(NameText::from(field)).is_empty()
    });
    (round && fields_ok, types::kinds().count())
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(34_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(types::kind_bits(Kind::Node(Node::Stylesheet)), field, start);
    builder.token(
        types::kind_bits(Kind::Token(Token::Ident)),
        field,
        start,
        end,
    );
    builder.leave_node(end);
    let table = TreeRead::finished(builder).as_ref();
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
    let point = PointProbe::new(name);
    let reader = super::factory::new(
        point.worker().at_point(name),
        ryo_provider_fixtures::cells(point.worker().at_point(name)),
        FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker().at_point(name))).clone(),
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
    let vocabulary = WalkVocabulary {
        grammar: Vec::new(),
        roots: vec!["stylesheet".into()],
        node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
        kinds: WalkKinds(expected),
        fields: FieldNames(
            ["none", "name", "value", "important"]
                .map(NameText::from)
                .to_vec(),
        ),
        fixed: FixedNames(Vec::new()),
    };
    assert_eq!(service.vocabulary(), vocabulary);
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::cells(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    ));
    for name in [
        "ryo_css::domain::syntax::service::kind_names",
        "ryo_css::domain::syntax::service::SyntaxService.node",
        "ryo_css::domain::syntax::service::SyntaxService.kind",
    ] {
        let point = PointProbe::new(name);
        point
            .verify_once(|| {
                check(&super::factory::new(
                    point.worker().at_point(name),
                    ryo_provider_fixtures::cells(point.worker().at_point(name)),
                    FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker().at_point(name)))
                        .clone(),
                ));
            })
            .expect("one worker measurement for the selected operation");
    }
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
