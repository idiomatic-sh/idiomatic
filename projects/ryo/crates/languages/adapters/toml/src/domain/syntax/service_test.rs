//! The `syntax` service's cases.
use super::types;
use super::types::Kind;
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
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::ValueKind;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::FixedNames;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::WalkKinds;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_replay::PointProbe;
use std::borrow::Cow;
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
    /// The names of the roles, in the order of their numbers, each with its number.
    Roles,
    /// What a kind of element is as a value.
    Value(Kind),
}

/// What a row asks.
type Input = Question;
/// The answer, as text.
type Value = Cow<'static, str>;
/// Infallible unit test.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value(Cow::Borrowed("true 32")),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value(Cow::Borrowed("error")),
    },
    Case {
        name: CaseName("there_is_one_extra"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value(Cow::Borrowed("1")),
    },
    Case {
        name: CaseName("every_role_is_named_by_its_number"),
        word: Word::Succeeds,
        input: || Question::Roles,
        expect: Expect::Value(Cow::Borrowed("0:none 1:key 2:val 3:simple-key")),
    },
    Case {
        name: CaseName("every_spelling_of_a_string_is_a_string"),
        word: Word::Succeeds,
        input: || Question::Value(Kind::Token(Token::MlLiteralString)),
        expect: Expect::Value(Cow::Borrowed("Some(String)")),
    },
    Case {
        name: CaseName("an_inline_table_is_an_inline_mapping"),
        word: Word::Succeeds,
        input: || Question::Value(Kind::Node(Node::InlineTable)),
        expect: Expect::Value(Cow::Borrowed("Some(InlineMapping)")),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_no_value"),
        word: Word::Succeeds,
        input: || Question::Value(Kind::Extra(Extra::Error)),
        expect: Expect::Value(Cow::Borrowed("None")),
    },
];

/// Evaluates one `syntax` service question.
fn subject(question: Input) -> Value {
    match question {
        Question::Every => {
            let round = types::kinds().all(|kind| {
                types::kind_of(types::kind_bits(kind)) == kind
                    && !<&str>::from(types::kind_name(kind)).is_empty()
            });
            Cow::Owned(format!("{round} {}", types::kinds().count()))
        }
        Question::Extra(extra) => Cow::Borrowed(<&str>::from(types::kind_name(Kind::Extra(extra)))),
        Question::Extras => Cow::Owned(
            types::kinds()
                .filter(|kind| matches!(kind, Kind::Extra(_)))
                .count()
                .to_string(),
        ),
        Question::Roles => Cow::Owned(
            Field::iter()
                .map(|field| {
                    format!(
                        "{}:{}",
                        u16::from(FieldCode::from(field)),
                        <&str>::from(NameText::from(field))
                    )
                })
                .collect::<Vec<_>>()
                .join(" "),
        ),
        Question::Value(kind) => Cow::Owned(format!("{:?}", Option::<ValueKind>::from(kind))),
    }
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(32_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(types::kind_bits(Kind::Node(Node::Toml)), field, start);
    builder.token(
        types::kind_bits(Kind::Token(Token::Comment)),
        field,
        start,
        end,
    );
    builder.leave_node(end);
    let table = TreeRead::finished(builder).as_ref();
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    let text = ByteSlice::from(b"#doc".as_slice());
    let short = ByteSlice::from(b"#do".as_slice());
    assert_eq!(
        service.node(FileId::from(2_u32), token),
        NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(service.kind(table, root), NameText::from("toml"));
    let name = "ryo_toml::domain::syntax::service::SyntaxService.token_text";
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
        roots: vec!["toml".into()],
        node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
        kinds: WalkKinds(expected),
        fields: FieldNames(
            ["none", "key", "val", "simple-key"]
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
        "ryo_toml::domain::syntax::service::kind_names",
        "ryo_toml::domain::syntax::service::SyntaxService.node",
        "ryo_toml::domain::syntax::service::SyntaxService.kind",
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
