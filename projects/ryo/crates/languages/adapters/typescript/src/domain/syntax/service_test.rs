//! The `syntax` service's cases.
use super::types;
use super::types::CommentText;
use super::types::Kind;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;

use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Flag;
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

/// What a row asks of the service.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Whether every kind's number names it again and every kind has a name, and how many kinds there are.
    Every,
    /// The name of an extra.
    Extra(Extra),
    /// How many extras there are.
    Extras,
    /// Whether a doc comment is distinguished from an empty block.
    Documentation,
}

/// What a row asks.
type Input = Question;
/// The answer, as text.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_kind_is_found_by_its_number_and_has_a_name"),
        word: Word::Succeeds,
        input: || Question::Every,
        expect: Expect::Value("true 203"),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value("error"),
    },
    Case {
        name: CaseName("extras_preserve_gaps_hashbangs_and_invalid_input"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value("3"),
    },
    Case {
        name: CaseName("documentation_comments_are_classified"),
        word: Word::Succeeds,
        input: || Question::Documentation,
        expect: Expect::Value("true"),
    },
];

fn subject(question: Input) -> Value {
    let answer = match question {
        Question::Every => {
            let round = types::kinds().all(|kind| {
                types::kind_of(types::kind_bits(kind)) == kind
                    && !<&str>::from(types::kind_name(kind)).is_empty()
            });
            format!("{round} {}", types::kinds().count())
        }
        Question::Extra(extra) => <&str>::from(types::kind_name(Kind::Extra(extra))).to_owned(),
        Question::Extras => types::kinds()
            .filter(|kind| matches!(kind, Kind::Extra(_)))
            .count()
            .to_string(),
        Question::Documentation => {
            let doc = Flag::from(CommentText(NameText::from("/** docs */"))) == Flag::Raised
                && Flag::from(CommentText(NameText::from("/**/"))) == Flag::Lowered;
            doc.to_string()
        }
    };
    Box::leak(answer.into_boxed_str())
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(203_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(
        types::kind_bits(Kind::Node(Node::AccessorProperty)),
        field,
        start,
    );
    builder.token(
        types::kind_bits(Kind::Token(Token::Identifier)),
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
    assert_eq!(
        service.kind(table, root),
        NameText::from("accessor-property")
    );
    let name = "ryo_typescript::domain::syntax::service::SyntaxService.token_text";
    let point = PointProbe::new(name);
    let reader = super::factory::new(
        point.worker().at_point(name),
        ryo_provider_fixtures::cells(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker().at_point(name))).clone(),
        crate::domain::fields::factory::new(point.worker().at_point(name)),
        FieldsServicePort::names,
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
    let declared = service.vocabulary();
    assert_ne!(declared.grammar, []);
    let vocabulary = WalkVocabulary {
        grammar: declared.grammar.clone(),
        roots: vec!["program".into()],
        node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
        kinds: WalkKinds(expected),
        fields:FieldNames("none alternate argument arguments attributes block body callee cases check-type children closing-element closing-fragment consequent constraint declaration declarations decorators default discriminant element-type element-types elements exported expr-name expression expressions extends extends-type false-type finalizer handler id implements imported index-type init initializer key label left literal local members meta module-reference name name-type namespace object object-type opening-element opening-fragment operator options param parameter parameter-name parameters params properties property qualifier quasi quasis return-type right source specifiers super-class super-type-arguments tag test true-type type-annotation type-arguments type-name type-parameter type-parameters types update value".split_whitespace().map(NameText::from).collect()),
        fixed: FixedNames(Vec::new()),
    };
    assert_eq!(declared, vocabulary);
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::cells(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        crate::domain::fields::factory::new(QuietKit),
        FieldsServicePort::names,
    ));
    for name in [
        "ryo_typescript::domain::syntax::service::kind_names",
        "ryo_typescript::domain::syntax::service::SyntaxService.node",
        "ryo_typescript::domain::syntax::service::SyntaxService.kind",
    ] {
        let point = PointProbe::new(name);
        point
            .verify_once(|| {
                check(&super::factory::new(
                    point.worker().at_point(name),
                    ryo_provider_fixtures::cells(QuietKit),
                    FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker().at_point(name)))
                        .clone(),
                    crate::domain::fields::factory::new(point.worker().at_point(name)),
                    FieldsServicePort::names,
                ));
            })
            .expect("one worker measurement for the selected operation");
    }
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
