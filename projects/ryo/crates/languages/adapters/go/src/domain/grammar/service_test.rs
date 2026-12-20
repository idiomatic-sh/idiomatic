//! The `grammar` service's cases: moving about the library's tree held as plain data, and where `go/ast` ends a node.

use super::interface::{GrammarAssemblyServicePort, GrammarServicePort, GrammarSpanServicePort};
use super::types::RawNodes;
use super::types::{
    ByteIndex, Concrete, GoText, GrammarForm, Index, Naming, NodeLink, NodePresence, Raw, Role,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use std::num::NonZeroU32;
mod assembly;
mod spans;

/// What a row asks of the small tree below.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Recreate every sibling and child link from parent-only preorder records.
    Assemble,
    /// The children of the root, in order and backwards.
    Children,
    /// How many children the root has, and how many are named and not comments.
    Counts,
    /// The child that plays a part, and the first spelling of a token.
    Parts,
    /// The form of the parent of a node.
    Parent,
    /// Where a node ends in `go/ast`.
    Ending(usize),
    /// Where the next token after a node starts.
    NextToken(usize),
    /// The place an empty label ends at.
    Label(usize),
}

type Input = Question;
/// The answer, as text.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parent_records_rebuild_both_sibling_directions_and_discard_old_nodes"),
        word: Word::Succeeds,
        input: || Question::Assemble,
        expect: Expect::Value("8"),
    },
    Case {
        name: CaseName("the_children_of_a_node_are_met_in_order_and_back"),
        word: Word::Succeeds,
        input: || Question::Children,
        expect: Expect::Value("2 3 4 | 4 3 2"),
    },
    Case {
        name: CaseName("a_comment_is_a_child_that_is_named_but_not_among_the_named"),
        word: Word::Succeeds,
        input: || Question::Counts,
        expect: Expect::Value("3 children, 2 named children, 1 without comments"),
    },
    Case {
        name: CaseName("a_child_is_found_by_the_part_it_plays_and_a_token_by_its_spelling"),
        word: Word::Succeeds,
        input: || Question::Parts,
        expect: Expect::Value("type at 2, lbrace at 3"),
    },
    Case {
        name: CaseName("a_node_knows_the_form_of_its_parent"),
        word: Word::Succeeds,
        input: || Question::Parent,
        expect: Expect::Value("Some(Labeled)"),
    },
    Case {
        name: CaseName("a_list_of_statements_ends_where_its_last_statement_does"),
        word: Word::Succeeds,
        input: || Question::Ending(5),
        expect: Expect::Value("30"),
    },
    Case {
        name: CaseName("the_next_token_is_the_start_of_the_next_node_that_is_no_comment"),
        word: Word::Succeeds,
        input: || Question::NextToken(3),
        expect: Expect::Value("20"),
    },
    Case {
        name: CaseName("a_label_with_no_statement_ends_where_the_next_token_starts"),
        word: Word::Succeeds,
        input: || Question::Label(1),
        expect: Expect::Value("20"),
    },
];

/// The places a node of the small tree is linked to: its parent, its first and last child, and its next and previous sibling.
#[derive(Clone, Copy)]
struct Links {
    parent: Option<usize>,
    first: Option<usize>,
    last: Option<usize>,
    next: Option<usize>,
    previous: Option<usize>,
}

/// A node of the small tree.
fn raw(
    form: GrammarForm,
    role: Option<Role>,
    naming: Naming,
    span: (usize, usize),
    links: Links,
) -> Raw {
    let place = |each: Option<usize>| {
        let val = each?;
        let num = u32::try_from(val).ok()?;
        NonZeroU32::new(num.saturating_add(1_u32)).map(NodeLink)
    };
    Raw {
        form,
        role,
        naming,
        presence: NodePresence::Read,
        start: ByteIndex(u32::try_from(span.0).unwrap_or(u32::MAX)),
        end: ByteIndex(u32::try_from(span.1).unwrap_or(u32::MAX)),
        parent: place(links.parent),
        first: place(links.first),
        last: place(links.last),
        next: place(links.next),
        previous: place(links.previous),
    }
}

/// The links of a node: its parent, first child, last child, next sibling and previous sibling.
const fn at(
    parent: Option<usize>,
    first: Option<usize>,
    last: Option<usize>,
    next: Option<usize>,
    previous: Option<usize>,
) -> Links {
    Links {
        parent,
        first,
        last,
        next,
        previous,
    }
}

/// The tree of `L: // c` and a statement list: a labeled statement (1) holding a name, a typed part, a comment and a colon, and a list
/// of statements (5) holding two statements. Indexes are the places of the table, the root being 0.
fn tree() -> Concrete<'static> {
    let named = Naming::Named;
    let bare = Naming::Anonymous;
    Concrete {
        nodes: RawNodes::from(vec![
            raw(
                GrammarForm::Source,
                None,
                named,
                (0, 30),
                at(None, Some(1), Some(5), None, None),
            ),
            raw(
                GrammarForm::Labeled,
                None,
                named,
                (0, 20),
                at(Some(0), Some(2), Some(4), Some(5), None),
            ),
            raw(
                GrammarForm::Name,
                Some(Role::Type),
                named,
                (0, 1),
                at(Some(1), None, None, Some(3), None),
            ),
            raw(
                GrammarForm::Spelled(Token::Lbrace),
                None,
                bare,
                (1, 2),
                at(Some(1), None, None, Some(4), Some(2)),
            ),
            raw(
                GrammarForm::Comment,
                None,
                named,
                (3, 8),
                at(Some(1), None, None, None, Some(3)),
            ),
            raw(
                GrammarForm::StatementList,
                None,
                named,
                (20, 30),
                at(Some(0), Some(6), Some(7), None, Some(1)),
            ),
            raw(
                GrammarForm::Name,
                None,
                named,
                (20, 25),
                at(Some(5), None, None, Some(7), None),
            ),
            raw(
                GrammarForm::Node(Node::EmptyStmt),
                None,
                named,
                (25, 30),
                at(Some(5), None, None, None, Some(6)),
            ),
        ]),
        text: GoText("L: {  // c\n                    a\n         b\n"),
    }
}

fn answer(question: Input) -> String {
    let tree = tree();
    let grammar = super::factory::new(QuietKit);
    let places = |found: Vec<Index>| {
        found
            .into_iter()
            .map(|each| each.0.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    match question {
        Question::Assemble => {
            let mut scratch = tree.nodes.clone();
            let rebuilt = grammar.assemble(
                tree.text,
                &mut scratch,
                tree.nodes.iter().copied().map(|raw| Raw {
                    first: None,
                    last: None,
                    previous: None,
                    next: None,
                    ..raw
                }),
            );
            assert_eq!(rebuilt, tree);
            rebuilt.nodes.len().to_string()
        }
        Question::Children => format!(
            "{} | {}",
            places(grammar.children(&tree, Index(1)).collect()),
            places(grammar.children_back(&tree, Index(1)).collect())
        ),
        Question::Counts => format!(
            "{} children, {} named children, {} without comments",
            usize::from(grammar.child_count(&tree, Index(1))),
            usize::from(grammar.named_count(&tree, Index(1))),
            grammar.named(&tree, Index(1)).count()
        ),
        Question::Parts => format!(
            "type at {}, lbrace at {}",
            Option::<Index>::from(grammar.field(&tree, Index(1), Role::Type))
                .map_or(0, |each| each.0),
            Option::<Index>::from(grammar.spelled(&tree, Index(1), Token::Lbrace))
                .map_or(0, |each| each.0)
        ),
        Question::Parent => format!(
            "{:?}",
            Option::<GrammarForm>::from(grammar.parent_form(&tree, Index(2)))
        ),
        Question::Ending(at) => grammar
            .ending(&tree, Index(u32::try_from(at).unwrap_or(u32::MAX)))
            .0
            .to_string(),
        Question::NextToken(at) => grammar
            .next_token(&tree, Index(u32::try_from(at).unwrap_or(u32::MAX)))
            .0
            .to_string(),
        Question::Label(at) => Option::<ByteIndex>::from(
            grammar.empty_label(&tree, Index(u32::try_from(at).unwrap_or(u32::MAX))),
        )
        .map_or_else(|| "none".to_owned(), |each| each.0.to_string()),
    }
}

fn subject(question: Input) -> Value {
    Box::leak(answer(question).into_boxed_str())
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Verify the complete table, traversal order and interpreted source positions.
fn check(service: &impl GrammarServicePort) {
    let input = tree();
    let label = Index(1);
    let mut broken = tree();
    let invalid = NonZeroU32::new(u32::MAX).map(NodeLink);
    let Some(first) = broken.nodes.first_mut() else {
        panic!("missing test root")
    };
    first.next = invalid;
    first.previous = invalid;
    let Some(parent) = broken.nodes.get_mut(1) else {
        panic!("missing test statement")
    };
    parent.first = invalid;
    parent.last = invalid;
    assert_eq!(service.children(&broken, label).next(), None);
    assert_eq!(service.children_back(&broken, label).next(), None);
    let name = Index(2);
    let expected = raw(
        GrammarForm::Name,
        Some(Role::Type),
        Naming::Named,
        (0, 1),
        at(Some(1), None, None, Some(3), None),
    );
    assert_eq!(service.raw(&input, name), expected);
    assert_eq!(service.form(&input, label), GrammarForm::Labeled);
    assert_eq!(service.stop(&input, Index(4)), ByteIndex(8));
    assert_eq!(
        service.parent_form(&input, name),
        super::types::ParentForm::Present(GrammarForm::Labeled)
    );
    assert_eq!(
        service.children(&input, label).collect::<Vec<_>>(),
        [name, Index(3), Index(4)]
    );
    assert_eq!(
        service.children_back(&input, label).collect::<Vec<_>>(),
        [Index(4), Index(3), name]
    );
    assert_eq!(service.named(&input, label).collect::<Vec<_>>(), [name]);
    assert_eq!(
        service.child_count(&input, label),
        ryo_language::Count::from(3_usize)
    );
    assert_eq!(
        service.named_count(&input, label),
        ryo_language::Count::from(2_usize)
    );
    assert_eq!(
        service.first(&input, label),
        super::types::GrammarNode::Present(name)
    );
    assert_eq!(
        service.field(&input, label, Role::Type),
        super::types::GrammarNode::Present(name)
    );
    assert_eq!(
        service.spelled(&input, label, Token::Lbrace),
        super::types::GrammarNode::Present(Index(3))
    );
    assert_eq!(service.next_token(&input, Index(3)), ByteIndex(20));
    assert_eq!(
        service.empty_label(&input, label),
        super::types::LabelEnd::Present(ByteIndex(20))
    );
    assert_eq!(service.written(&input, name), GoText("L"));
}
