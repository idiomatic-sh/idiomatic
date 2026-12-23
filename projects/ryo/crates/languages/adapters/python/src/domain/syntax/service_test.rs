//! Unit tests for `domain::syntax`: kind bit round-tripping and unique kind names.
use super::types;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::{Category, Node};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::types::FixedCatalog;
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
    for kind in types::kinds() {
        let bits = types::kind_bits(kind);
        if types::kind_of(bits) != kind {
            return format!("kind {kind:?} did not round-trip bits {bits:?}");
        }
        let name = <&str>::from(types::kind_name(kind));
        if name.is_empty() {
            return format!("kind {kind:?} had empty name");
        }
        if !seen_names.insert(name) {
            return format!("duplicate kind name `{name}`");
        }
        if !seen_bits.insert(u16::from(bits)) {
            return format!("duplicate kind bits for {kind:?}");
        }
        if matches!(kind, Kind::Token(_) | Kind::Extra(_))
            && Category::from(kind) != Category::Other
        {
            return format!("non-node kind {kind:?} had non-Other category");
        }
    }
    if seen_names.is_empty() {
        return "syntax must declare at least one kind".to_owned();
    }
    String::new()
}

/// Select a distinct vocabulary to prove forwarding.
const fn fixed() -> FixedCatalog {
    FixedCatalog {
        concepts: &[&[NameText("fixture"), NameText(""), NameText("fixture")]],
        builtins: &[],
        catalogs: &[],
    }
}

/// Check the selected grammar against the independent provider corpus.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(19_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(types::kind_bits(Kind::Node(Node::Module)), field, start);
    builder.token(
        types::kind_bits(Kind::Token(Token::Name)),
        field,
        start,
        end,
    );
    builder.leave_node(end);
    let table = TreeRead::finished(builder).as_ref();
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    let text = ByteSlice::from(b"name".as_slice());
    let short = ByteSlice::from(b"key".as_slice());
    assert_eq!(
        service.node(FileId::from(2_u32), token),
        NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(service.kind(table, root), NameText::from("module"));
    let name = "ryo_python::domain::syntax::service::SyntaxService.token_text";
    let point = PointProbe::new(name);
    let reader = super::factory::new(
        point.worker().at_point(name),
        ryo_provider_fixtures::cells(point.worker().at_point(name)),
        FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker().at_point(name))).clone(),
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
    let vocabulary = WalkVocabulary {
        grammar: Vec::new(),
        roots: vec!["module".into()],
        node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
        kinds: WalkKinds(
            include_str!("../../../tests/fixtures/vocabulary/expected.txt")
                .lines()
                .map(NameText::from)
                .collect(),
        ),
        fields: FieldNames(
            include_str!("../../../tests/fixtures/field_names/expected.txt")
                .lines()
                .map(NameText::from)
                .collect(),
        ),
        fixed: FixedNames(vec![NameText::from("fixture")]),
    };
    assert_eq!(service.vocabulary(), vocabulary);
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::cells(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        crate::domain::labels::factory::new(QuietKit),
        fixed(),
    ));

    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
