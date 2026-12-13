//! The `syntax` service's cases.

use super::interface::Syntax as _;
use super::service::{KIND_COUNT, SyntaxService, kind_bits, kind_name, kind_of, kinds};
use super::types::{Kind, Rootness, SiblingOrder};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::ReadSyntax as _;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, Offset, Position, TreeWrite as _, finished, writer,
};
use std::collections::BTreeSet;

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
    /// Writes a minimal tree through `GoTreeWriter` and checks `kind`, `is_root`, and `before`.
    WrittenTree,
    /// Check both completeness flags after the parser reports a diagnostic.
    DiagnosedTree,
    /// Which tokens, nodes and extras retain the source text.
    Carriage,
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
        expect: Expect::Value("true Complete Complete"),
    },
    Case {
        name: CaseName("one_parser_diagnostic_marks_syntax_and_lexical_coverage_incomplete"),
        word: Word::Succeeds,
        input: || Question::DiagnosedTree,
        expect: Expect::Value("true Incomplete Incomplete"),
    },
    Case {
        name: CaseName("only_tokens_and_six_named_extras_carry_source_text"),
        word: Word::Succeeds,
        input: || Question::Carriage,
        expect: Expect::Value(
            "tokens=true nodes=false extras=whitespace,error,mod-word,mod-l-paren,mod-r-paren,mod-comment",
        ),
    },
];

fn carriage() -> String {
    let syntax = SyntaxService::new(crate::fixtures::contract::QuietKit);
    let carries =
        |kind: Kind| syntax.spells(kind_bits(kind)) == ryo_language::TextCarriage::Carries;
    let tokens = kinds()
        .filter(|kind| matches!(kind, Kind::Token(_)))
        .all(carries);
    let nodes = kinds()
        .filter(|kind| matches!(kind, Kind::Node(_)))
        .any(carries);
    let extras = kinds()
        .filter(|kind| matches!(kind, Kind::Extra(_)) && carries(*kind))
        .map(|kind| <&str>::from(kind_name(kind)))
        .collect::<Vec<_>>()
        .join(",");
    format!("tokens={tokens} nodes={nodes} extras={extras}")
}

fn subject(question: Input) -> Value {
    let answer = match question {
        Question::Every => {
            let round = usize::from(KIND_COUNT) == kinds().count()
                && kinds().all(|kind| {
                    kind_of(kind_bits(kind)) == kind && !<&str>::from(kind_name(kind)).is_empty()
                });
            format!("{round} {}", kinds().count())
        }
        Question::Extra(extra) => <&str>::from(kind_name(Kind::Extra(extra))).to_owned(),
        Question::Extras => kinds()
            .filter(|kind| matches!(kind, Kind::Extra(_)))
            .count()
            .to_string(),
        Question::Named(kind) => <&str>::from(kind_name(kind)).to_owned(),
        Question::Distinct => {
            let names: BTreeSet<&str> = kinds().map(|kind| <&str>::from(kind_name(kind))).collect();
            (names.len() == kinds().count()).to_string()
        }
        Question::Places => {
            let numbers: Vec<u16> = kinds().map(|kind| u16::from(kind_bits(kind))).collect();
            let expected: Vec<u16> = (0..u16::try_from(numbers.len()).unwrap_or(0)).collect();
            (numbers == expected).to_string()
        }
        Question::Unnumbered => {
            <&str>::from(kind_name(kind_of(ryo_language::KindBits::from(u16::MAX)))).to_owned()
        }
        Question::Standard => {
            let names: BTreeSet<&str> = kinds().map(|kind| <&str>::from(kind_name(kind))).collect();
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
        Question::Carriage => carriage(),
        Question::WrittenTree | Question::DiagnosedTree => {
            let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
                crate::fixtures::contract::QuietKit,
            ));
            let mut builder = writer(&mut table, Count::from(kinds().count()));
            builder.enter_node(
                kind_bits(Kind::Node(Node::File)),
                FieldCode::from(0_u16),
                Offset::from(0_u32),
            );
            builder.token(
                kind_bits(Kind::Token(Token::Package)),
                FieldCode::from(0_u16),
                Offset::from(0_u32),
                Offset::from(7_u32),
            );
            builder.token(
                kind_bits(Kind::Token(Token::Ident)),
                FieldCode::from(0_u16),
                Offset::from(8_u32),
                Offset::from(9_u32),
            );
            if matches!(question, Question::DiagnosedTree) {
                builder.diagnose(
                    Offset::from(8_u32),
                    Offset::from(9_u32),
                    "unexpected token".into(),
                );
            }
            builder.leave_node(Offset::from(9_u32));
            let built = finished(&mut builder);
            let tree = WalkedTree {
                table: built,
                source: ByteSlice::from(b"package p".as_slice()),
                file: FileId::from(0_u32),
            };
            let root = Position::from(0_u32);
            let first = Position::from(1_u32);
            let second = Position::from(2_u32);
            let ok = tree.kind(root) == Kind::Node(Node::File)
                && tree.is_root(root) == Rootness::Root
                && tree.before(first, second) == SiblingOrder::Before;
            let coverage =
                SyntaxService::new(crate::fixtures::contract::QuietKit).completeness(tree);
            format!("{ok} {:?} {:?}", coverage.syntax, coverage.lexical)
        }
    };
    Box::leak(answer.into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
