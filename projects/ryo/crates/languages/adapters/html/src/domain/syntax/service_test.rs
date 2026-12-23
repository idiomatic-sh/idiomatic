//! The `syntax` service's cases.
use super::constants::TARGET_PROPERTY;
use super::types;
use super::types::{Kind, Property};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Field;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::PropertyId;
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

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// The name of an extra.
    Extra(Extra),
    /// How many extras there are.
    Extras,
    /// The names of the roles, in the order of their numbers, each number its place.
    Fields,
    /// Whether the number a resolved target is kept under is the one after the DOM scalar properties and none of theirs.
    TargetProperty,
}

/// What a row asks.
type Input = Question;
/// The answer, as owned text.
type Value = String;
/// Unused failure type for infallible cases.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("there_is_one_extra"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_roles_are_the_properties_and_the_attribute_numbered_in_order"),
        word: Word::Succeeds,
        input: || Question::Fields,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_resolved_target_is_kept_under_the_number_after_the_dom_properties"),
        word: Word::Succeeds,
        input: || Question::TargetProperty,
        expect: Expect::Value(String::new()),
    },
];

/// Evaluates one `syntax` vocabulary question and verifies its exact result.
fn subject(question: Input) -> Value {
    let (actual, expected) = match question {
        Question::Every => {
            let round = types::kinds().all(|kind| {
                types::kind_of(types::kind_bits(kind)) == kind
                    && !<&str>::from(types::kind_name(kind)).is_empty()
            });
            (format!("{round} {}", types::kinds().count()), "true 21")
        }
        Question::Extra(extra) => (
            <&str>::from(types::kind_name(Kind::Extra(extra))).to_owned(),
            "error",
        ),
        Question::Fields => {
            let numbered = Field::iter()
                .enumerate()
                .all(|(place, field)| usize::from(u16::from(FieldCode::from(field))) == place);
            let names = Field::iter()
                .map(|field| <&str>::from(NameText::from(field)))
                .collect::<Vec<_>>()
                .join("|");
            (
                format!("{numbered} {names}"),
                "true none|attribute|name|namespace|prefix|value|public-id|system-id|document-mode",
            )
        }
        Question::TargetProperty => {
            let dom = [
                Property::Name,
                Property::Namespace,
                Property::Prefix,
                Property::Value,
                Property::PublicId,
                Property::SystemId,
                Property::DocumentMode,
            ]
            .map(|property| u16::from(PropertyId::from(property)));
            let target_raw = u16::from(TARGET_PROPERTY);
            let after = dom.iter().max().map(|last| last + 1_u16);
            (
                (after == Some(target_raw) && !dom.contains(&target_raw)).to_string(),
                "true",
            )
        }
        Question::Extras => (
            types::kinds()
                .filter(|kind| matches!(kind, Kind::Extra(_)))
                .count()
                .to_string(),
            "1",
        ),
    };
    assert_eq!(actual, expected, "unexpected syntax service answer");
    String::new()
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(21_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(types::kind_bits(Kind::Node(Node::SourceFile)), field, start);
    builder.token(
        types::kind_bits(Kind::Token(Token::Characters)),
        field,
        start,
        end,
    );
    builder.leave_node(end);
    let table = TreeRead::finished(builder).as_ref();
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    let text = ByteSlice::from(b"null".as_slice());
    let short = ByteSlice::from(b"nul".as_slice());
    assert_eq!(
        service.node(FileId::from(2_u32), token),
        NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(service.kind(table, root), NameText::from("source-file"));
    let name = "ryo_html::domain::syntax::service::SyntaxService.token_text";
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
        roots: vec!["source-file".into()],
        node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
        kinds: WalkKinds(expected),
        fields: FieldNames(
            [
                "none",
                "attribute",
                "name",
                "namespace",
                "prefix",
                "value",
                "public-id",
                "system-id",
                "document-mode",
            ]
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
        "ryo_html::domain::syntax::service::kind_names",
        "ryo_html::domain::syntax::service::SyntaxService.node",
        "ryo_html::domain::syntax::service::SyntaxService.kind",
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
