//! Rust tree navigation, ancestry and type classification.

use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use crate::domain::syntax::types::Typeness;
use crate::domain::tokens::types::Token;
use ryo_language::{Position, Tree};

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;

/// What a row asks.
#[derive(Clone, Copy)]
enum Question {
    /// Codes, meanings and vocabulary use the same selected grammar.
    Grammar,
    /// Whether the first element of a kind of a source has a child of a kind.
    Child(&'static str, Kind, Kind),
    /// Whether the node after the first token of a kind under the first element of a kind of a source is a type.
    TypeAfter(&'static str, Kind, Kind),
    /// The kinds above the first element of a kind of a source, nearest first.
    Above(&'static str, Kind),
    /// Positions reached when a malformed table cycles between two elements.
    CyclicParents,
    /// Whether the first element of a kind of a source is a type.
    IsType(&'static str, Kind),
}

/// What an answer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// Whether an element was found.
    Found(bool),
    /// Whether something is a type.
    Type(Typeness),
    /// The kinds above an element.
    Above(&'static [Kind]),
    /// The first two ancestors and termination of a malformed chain.
    Parents([Option<u32>; 3]),
}
type Value = Answer;
type Input = Question;
type Failure = ();

fn with_tree<T>(source: &str, ask: impl FnOnce(&Tree<'_>) -> Option<T>) -> Result<T, Failure> {
    let (elements, _symbols, _) =
        table_of(&tree_of(source).expect("a tree is written for the source"));
    ask(&Tree {
        elements: &elements,
        source: ryo_language::ByteSlice::from(source.as_bytes()),
        file: ryo_language::FileId::from(0),
    })
    .ok_or(())
}

/// The first element of kind `wanted`.
fn first(tree: &Tree<'_>, wanted: Kind) -> Option<Position> {
    ryo_language::ElementReads::positions(&ryo_language::ElementReadsService, tree.elements)
        .find(|at| crate::fixtures::contracts::reader().kind(tree, *at) == wanted)
}

fn subject(question: Input) -> Result<Value, Failure> {
    let syntax = crate::fixtures::contracts::reader();
    match question {
        Question::Grammar => {
            use std::sync::atomic::Ordering;
            let grammar = crate::fixtures::kinds::GrammarProbe::default();
            let reader = crate::composition::reader_with_grammar(
                ryo_language::ElementReadsService,
                grammar.clone(),
                crate::fixtures::contract::QuietKit,
            );
            let expected = Kind::Node(Node::Fn);
            let actual = reader.kind_of(reader.kind_bits(expected));
            let _names = reader.kind_names();
            assert_eq!(grammar.encoded.load(Ordering::Relaxed), 1);
            assert_eq!(grammar.decoded.load(Ordering::Relaxed), 1);
            assert_eq!(grammar.names.load(Ordering::Relaxed), 1);
            Ok(Answer::Found(actual == expected))
        }
        Question::Child(source, parent, wanted) => with_tree(source, |tree| {
            Some(Answer::Found(
                syntax.child(tree, first(tree, parent)?, wanted).is_some(),
            ))
        }),
        Question::TypeAfter(source, parent, marker) => with_tree(source, |tree| {
            let annotation = syntax.node_after(tree, first(tree, parent)?, marker)?;
            Some(Answer::Type(syntax.is_type(tree, annotation)))
        }),
        Question::CyclicParents => with_tree("fn run() {}", |tree| {
            use crate::fixtures::{
                contract::QuietKit,
                detached::{ScriptedElements, Traversal},
            };
            let reader = crate::rust_reader(
                ScriptedElements(ryo_language::ElementReadsService, Traversal::Cyclic),
                QuietKit,
            );
            let mut ancestors = reader.ancestors(tree, Position::from(2)).map(u32::from);
            Some(Answer::Parents([
                ancestors.next(),
                ancestors.next(),
                ancestors.next(),
            ]))
        }),
        Question::Above(source, wanted) => with_tree(source, |tree| {
            let above: Vec<Kind> = syntax
                .ancestors(tree, first(tree, wanted)?)
                .map(|each| syntax.kind(tree, each))
                .collect();
            Some(Answer::Above(Box::leak(above.into_boxed_slice())))
        }),
        Question::IsType(source, wanted) => with_tree(source, |tree| {
            Some(Answer::Type(syntax.is_type(tree, first(tree, wanted)?)))
        }),
    }
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("codes_kind_lookups_and_vocabulary_use_the_bound_grammar"),
        word: Word::Succeeds,
        input: || Question::Grammar,
        expect: Expect::Value(Answer::Found(true)),
    },
    Case {
        name: CaseName("a_child_is_found_by_its_kind"),
        word: Word::Succeeds,
        input: || Question::Child("fn run() {}", Kind::Node(Node::Fn), Kind::Node(Node::Name)),
        expect: Expect::Value(Answer::Found(true)),
    },
    Case {
        name: CaseName("a_child_of_another_kind_is_not_found"),
        word: Word::Succeeds,
        input: || {
            Question::Child(
                "fn run() {}",
                Kind::Node(Node::Fn),
                Kind::Node(Node::RetType),
            )
        },
        expect: Expect::Value(Answer::Found(false)),
    },
    Case {
        name: CaseName("the_node_after_a_marker_is_found"),
        word: Word::Succeeds,
        input: || {
            Question::TypeAfter(
                "fn run(value: u8) {}",
                Kind::Node(Node::Param),
                Kind::Token(Token::Colon),
            )
        },
        expect: Expect::Value(Answer::Type(Typeness::Type)),
    },
    Case {
        name: CaseName("cyclic_parents_stop_at_the_preorder_bound"),
        word: Word::Succeeds,
        input: || Question::CyclicParents,
        expect: Expect::Value(Answer::Parents([Some(1), Some(2), None])),
    },
    Case {
        name: CaseName("the_root_has_no_ancestors"),
        word: Word::Succeeds,
        input: || Question::Above("fn run() {}", Kind::Node(Node::SourceFile)),
        expect: Expect::Value(Answer::Above(&[])),
    },
    Case {
        name: CaseName("the_block_ancestors_stop_at_the_root"),
        word: Word::Succeeds,
        input: || Question::Above("fn run() {}", Kind::Node(Node::BlockExpr)),
        expect: Expect::Value(Answer::Above(&[
            Kind::Node(Node::Fn),
            Kind::Node(Node::SourceFile),
        ])),
    },
    Case {
        name: CaseName("the_ancestors_run_up_to_the_root"),
        word: Word::Succeeds,
        input: || Question::Above("fn run() {}", Kind::Node(Node::Name)),
        expect: Expect::Value(Answer::Above(&[
            Kind::Node(Node::Fn),
            Kind::Node(Node::SourceFile),
        ])),
    },
    Case {
        name: CaseName("a_result_wrapper_is_not_a_type"),
        word: Word::Succeeds,
        input: || Question::IsType("fn run() -> u8 { 0 }", Kind::Node(Node::RetType)),
        expect: Expect::Value(Answer::Type(Typeness::NotType)),
    },
    Case {
        name: CaseName("what_a_result_wrapper_holds_is"),
        word: Word::Succeeds,
        input: || Question::IsType("fn run() -> u8 { 0 }", Kind::Node(Node::PathType)),
        expect: Expect::Value(Answer::Type(Typeness::Type)),
    },
    Case {
        name: CaseName("a_token_is_not_a_type"),
        word: Word::Succeeds,
        input: || Question::IsType("fn run() {}", Kind::Token(Token::Ident)),
        expect: Expect::Value(Answer::Type(Typeness::NotType)),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
