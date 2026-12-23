//! The `syntax` service's cases.

use super::types;
use super::types::{Kind, Rootness, SiblingOrder};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;

use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::RolesServicePort;
use crate::domain::roles::types::AstField;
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
use std::collections::BTreeSet;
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
    /// The name of a kind.
    Named(Kind),
    /// Whether the names of the kinds are all different.
    Distinct,
    /// Whether the numbers of the kinds are their places.
    Places,
    /// The kind of a number no kind has.
    Unnumbered,
    /// Whether the kinds are named as `go/ast` and `go/token` name them, in kebab case.
    Standard,
    /// Writes a minimal tree through the worker writer and checks `kind`, `is_root`, and `before`.
    WrittenTree,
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
        expect: Expect::Value("true 147"),
    },
    Case {
        name: CaseName("text_the_parser_could_not_read_is_an_error"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Error),
        expect: Expect::Value("error"),
    },
    Case {
        name: CaseName("white_space_is_an_extra"),
        word: Word::Succeeds,
        input: || Question::Extra(Extra::Whitespace),
        expect: Expect::Value("whitespace"),
    },
    Case {
        name: CaseName("there_are_nine_extras_the_two_of_a_go_source_and_the_seven_of_a_go_mod"),
        word: Word::Succeeds,
        input: || Question::Extras,
        expect: Expect::Value("9"),
    },
    Case {
        name: CaseName("a_token_that_is_also_a_node_ends_in_token"),
        word: Word::Succeeds,
        input: || Question::Named(Kind::Token(Token::Ident)),
        expect: Expect::Value("ident-token"),
    },
    Case {
        name: CaseName("the_package_keyword_is_not_the_package_node"),
        word: Word::Succeeds,
        input: || Question::Named(Kind::Token(Token::Package)),
        expect: Expect::Value("package-token"),
    },
    Case {
        name: CaseName("the_names_of_the_kinds_are_all_different"),
        word: Word::Succeeds,
        input: || Question::Distinct,
        expect: Expect::Value("true"),
    },
    Case {
        name: CaseName("the_numbers_of_the_kinds_are_their_places"),
        word: Word::Succeeds,
        input: || Question::Places,
        expect: Expect::Value("true"),
    },
    Case {
        name: CaseName("a_number_no_kind_has_is_an_illegal_token"),
        word: Word::Succeeds,
        input: || Question::Unnumbered,
        expect: Expect::Value("illegal"),
    },
    Case {
        name: CaseName("the_names_are_those_of_go_ast_and_go_token_in_kebab_case"),
        word: Word::Succeeds,
        input: || Question::Standard,
        expect: Expect::Value("true"),
    },
    Case {
        name: CaseName("tree_writer_and_navigation_read_root_and_sibling_order"),
        word: Word::Succeeds,
        input: || Question::WrittenTree,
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
        Question::Named(kind) => <&str>::from(types::kind_name(kind)).to_owned(),
        Question::Distinct => {
            let names: BTreeSet<&str> = types::kinds()
                .map(|kind| <&str>::from(types::kind_name(kind)))
                .collect();
            (names.len() == types::kinds().count()).to_string()
        }
        Question::Places => {
            let numbers: Vec<u16> = types::kinds()
                .map(|kind| u16::from(types::kind_bits(kind)))
                .collect();
            let expected: Vec<u16> = (0..u16::try_from(numbers.len()).unwrap_or(0)).collect();
            (numbers == expected).to_string()
        }
        Question::Unnumbered => {
            <&str>::from(types::kind_name(types::kind_of(KindBits::from(u16::MAX)))).to_owned()
        }
        Question::Standard => {
            let names: BTreeSet<&str> = types::kinds()
                .map(|kind| <&str>::from(types::kind_name(kind)))
                .collect();
            [
                "func-decl",
                "index-list-expr",
                "type-switch-stmt",
                "and-not-assign",
                "lparen",
                "whitespace",
            ]
            .iter()
            .all(|expected| names.contains(expected))
            .to_string()
        }
        Question::WrittenTree => {
            let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
            let builder = TreeRead::writer(&mut table, Count::from(types::kinds().count()));
            builder.enter_node(
                types::kind_bits(Kind::Node(Node::File)),
                FieldCode::from(0_u16),
                Offset::from(0_u32),
            );
            builder.token(
                types::kind_bits(Kind::Token(Token::Package)),
                FieldCode::from(0_u16),
                Offset::from(0_u32),
                Offset::from(7_u32),
            );
            builder.token(
                types::kind_bits(Kind::Token(Token::Ident)),
                FieldCode::from(0_u16),
                Offset::from(8_u32),
                Offset::from(9_u32),
            );
            builder.leave_node(Offset::from(9_u32));
            let built = TreeRead::finished(builder).as_ref();

            let root = Position::from(0_u32);
            let first = Position::from(1_u32);
            let second = Position::from(2_u32);
            let ok = Kind::from((built, root)) == Kind::Node(Node::File)
                && Rootness::from((built, root)) == Rootness::Root
                && SiblingOrder::from((built, first, second)) == SiblingOrder::Before;
            ok.to_string()
        }
    };
    Box::leak(answer.into_boxed_str())
}

/// Compare the complete ordered vocabulary with the independent replay answer.
fn check(service: &impl SyntaxServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut tree, Count::from(147_usize));
    let field = FieldCode::from(0_u16);
    let start = Offset::from(0_u32);
    let end = Offset::from(4_u32);
    builder.enter_node(types::kind_bits(Kind::Node(Node::File)), field, start);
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
    let text = ByteSlice::from(b"null".as_slice());
    let short = ByteSlice::from(b"nul".as_slice());
    assert_eq!(
        service.node(FileId::from(2_u32), token),
        NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(service.kind(table, root), NameText::from("file"));
    let name = "ryo_go::domain::syntax::service::SyntaxService.token_text";
    let point = PointProbe::new(name);
    let reader = super::factory::new(
        point.worker().at_point(name),
        ryo_provider_fixtures::cells(point.worker().at_point(name)),
        FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker().at_point(name))).clone(),
        crate::domain::roles::factory::new(
            point.worker().at_point(name),
            crate::domain::siblings::factory::new(point.worker().at_point(name)),
        ),
        RolesServicePort::vocabulary,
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
        roots: vec!["file".into()],
        node_kinds: usize::from(ryo_language::kinds!(@count Node)).into(),
        kinds: WalkKinds(expected),
        fields: FieldNames({
            AstField::iter()
                .map(|role| NameText::from(<&'static str>::from(role)))
                .collect()
        }),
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
        crate::domain::roles::factory::new(
            QuietKit,
            crate::domain::siblings::factory::new(QuietKit),
        ),
        RolesServicePort::vocabulary,
    ));
    for name in [
        "ryo_go::domain::syntax::service::kind_names",
        "ryo_go::domain::syntax::service::SyntaxService.node",
        "ryo_go::domain::syntax::service::SyntaxService.kind",
    ] {
        let point = PointProbe::new(name);
        point
            .verify_once(|| {
                check(&super::factory::new(
                    point.worker().at_point(name),
                    ryo_provider_fixtures::cells(point.worker().at_point(name)),
                    FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker().at_point(name)))
                        .clone(),
                    crate::domain::roles::factory::new(
                        point.worker().at_point(name),
                        crate::domain::siblings::factory::new(point.worker().at_point(name)),
                    ),
                    RolesServicePort::vocabulary,
                ));
            })
            .expect("one worker measurement for the selected operation");
    }
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
