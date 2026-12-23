//! The `syntax` service's cases.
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
use ryo_language::KindBits;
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
}

/// What a row asks.
type Input = Question;
/// The answer, as text.
type Value = &'static str;
/// Syntax vocabulary checks never fail.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value("true 19"),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value("error"),
    },
    Case {
        name: CaseName("there_are_three_extras"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value("3"),
    },
    Case {
        name: CaseName("every_role_is_named_by_its_number"),
        word: Word::Succeeds,
        input: || Question::Roles,
        expect: Expect::Value("0:none 1:name 2:value"),
    },
];

/// Answers one syntax vocabulary question.
fn subject(question: Input) -> Value {
    let answer = match question {
        Question::Every => {
            let round = crate::fixtures::kinds::all().all(|kind| {
                Kind::from(KindBits::from(kind)) == kind
                    && !<&str>::from(NameText::from(kind)).is_empty()
            });
            format!("{round} {}", crate::fixtures::kinds::all().count())
        }
        Question::Extra(extra) => <&str>::from(NameText::from(Kind::Extra(extra))).to_owned(),
        Question::Extras => crate::fixtures::kinds::all()
            .filter(|kind| matches!(kind, Kind::Extra(_)))
            .count()
            .to_string(),
        Question::Roles => Field::iter()
            .map(|field| {
                format!(
                    "{}:{}",
                    u16::from(FieldCode::from(field)),
                    <&str>::from(NameText::from(field))
                )
            })
            .collect::<Vec<_>>()
            .join(" "),
    };
    match answer.as_str() {
        "true 19" => "true 19",
        "error" => "error",
        "3" => "3",
        "0:none 1:name 2:value" => "0:none 1:name 2:value",
        _ => "unexpected",
    }
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(19_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(KindBits::from(Kind::Node(Node::JsonText)), field, start);
    builder.token(KindBits::from(Kind::Token(Token::Null)), field, start, end);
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
    assert_eq!(service.kind(table, root), NameText::from("json-text"));
    let name = "ryo_json::domain::syntax::service::SyntaxService.token_text";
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
        roots: vec!["json-text".into()],
        node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
        kinds: WalkKinds(expected),
        fields: FieldNames(["none", "name", "value"].map(NameText::from).to_vec()),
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
        "ryo_json::domain::syntax::service::kind_names",
        "ryo_json::domain::syntax::service::SyntaxService.node",
        "ryo_json::domain::syntax::service::SyntaxService.kind",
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
