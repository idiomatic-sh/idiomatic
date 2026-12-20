//! The `pieces` service's cases: the nodes and tokens found are kept in the order of the file, and a string keeps its source span.

use super::interface::NodePiecesServicePort as _;
use super::interface::{PieceOrderingServicePort as _, PiecesServicePort};
use super::types::AstPieces;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::grammar::interface::{GrammarServicePort, GrammarSpanServicePort};
use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::domain::tree_shapes::interface::TreeShapesServicePort as _;
use crate::domain::tree_shapes::types::ShapeVisitStack;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::reading as found;
use std::borrow::Cow;
mod ordering;

/// What a row finds.
#[derive(Clone, Copy, Debug)]
enum Finding {
    /// Nodes over the same bytes, found outer first, and one that starts earlier found last.
    Nodes,
    /// A string and its following operator with their original spans.
    Strings,
}

type Input = Finding;
/// The answer, as text.
type Value = Cow<'static, str>;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName(
            "nodes_are_ordered_by_where_they_start_then_by_how_far_they_reach_then_by_when_they_were_found",
        ),
        word: Word::Succeeds,
        input: || Finding::Nodes,
        expect: Expect::Value(Cow::Borrowed(
            "FuncDecl 0..9, FuncType 0..8, FieldList 4..8, Field 5..7, Ident 5..7",
        )),
    },
    Case {
        name: CaseName("a_string_keeps_its_source_span_before_the_operator"),
        word: Word::Succeeds,
        input: || Finding::Strings,
        expect: Expect::Value(Cow::Borrowed("String 0..3, Add 3..4")),
    },
];

fn answer(finding: Input) -> String {
    let mut pieces = AstPieces::default();
    let writer = super::factory::new(QuietKit, crate::domain::grammar::factory::new(QuietKit));
    match finding {
        Finding::Nodes => {
            writer.node(&mut pieces, Node::FieldList, ByteIndex(4), ByteIndex(8));
            writer.node(&mut pieces, Node::Field, ByteIndex(5), ByteIndex(7));
            writer.node(&mut pieces, Node::Ident, ByteIndex(5), ByteIndex(7));
            writer.node(&mut pieces, Node::FuncType, ByteIndex(0), ByteIndex(8));
            writer.node(&mut pieces, Node::FuncDecl, ByteIndex(0), ByteIndex(9));
            writer.arrange(&mut pieces);
            pieces
                .nodes
                .iter()
                .map(|each| format!("{:?} {}..{}", each.kind, each.start.0, each.end.0))
                .collect::<Vec<_>>()
                .join(", ")
        }
        Finding::Strings => {
            writer.token(&mut pieces, Token::String, ByteIndex(0), ByteIndex(3));
            writer.token(&mut pieces, Token::Add, ByteIndex(3), ByteIndex(4));
            pieces
                .lexemes
                .iter()
                .map(|each| format!("{:?} {}..{}", each.kind, each.span.start.0, each.span.end.0))
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

fn subject(finding: Input) -> Value {
    Value::Owned(answer(finding))
}

#[test]
fn succeeds() {
    discovery_uses_the_selected_result_spans();
    check(&super::factory::new(
        QuietKit,
        crate::domain::grammar::factory::new(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Translate every span so an uninstrumented path cannot produce the expected rows.
#[derive(Clone)]
struct ResultSpans<G>(G);

impl<G: GrammarServicePort> GrammarSpanServicePort for ResultSpans<G> {
    fn start(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        ByteIndex(self.0.start(tree, at).0.saturating_add(1))
    }

    fn ending(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        ByteIndex(self.0.ending(tree, at).0.saturating_add(1))
    }
}

/// Both result nodes must use the selected writer's start and end on each file.
fn discovery_uses_the_selected_result_spans() {
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    let (shapes, _) = crate::fixtures::reading::tree_shapes(QuietKit, grammar, |kit, selected| {
        super::factory::new(kit, ResultSpans(selected))
    });
    let mut pending = ShapeVisitStack::default();
    for (source, start, end) in [
        ("package p\nfunc f() int {return 1}\n", 19, 22),
        ("package p\nfunc goLong() string {return \"\"}\n", 24, 30),
    ] {
        let (tree, _) = found::construct(source, GrammarForm::Function);
        let mut pieces = AstPieces::default();
        shapes.find_into(&tree, &mut pieces, &mut pending);
        let results = pieces
            .nodes
            .iter()
            .filter(|node| {
                matches!(node.kind, Node::FieldList | Node::Field) && node.start >= ByteIndex(start)
            })
            .map(|node| (node.kind, node.start.0, node.end.0))
            .collect::<Vec<_>>();
        assert_eq!(
            results,
            [
                (Node::FieldList, start + 1, end + 1),
                (Node::Field, start + 1, end + 1)
            ]
        );
    }
}

/// Check writes into an initially empty syntax table.
fn check(service: &impl PiecesServicePort) {
    let (tree, at) = found::construct("package p\n", GrammarForm::Name);

    let mut over_pieces = AstPieces::default();
    let expected_over = found::placed(&[(Node::Ident, 8, 9)]);
    assert_ne!(over_pieces, expected_over);
    service.over(&mut over_pieces, &tree, Node::Ident, at);
    assert_eq!(over_pieces, expected_over);

    let mut node_pieces = AstPieces::default();
    let expected_node = found::placed(&[(Node::Field, 3, 9)]);
    assert_ne!(node_pieces, expected_node);
    service.node(&mut node_pieces, Node::Field, ByteIndex(3), ByteIndex(9));
    assert_eq!(node_pieces, expected_node);

    let mut token_pieces = AstPieces::default();
    let expected_token = AstPieces {
        lexemes: vec![super::types::Lexeme {
            kind: Token::Ident,
            span: ByteIndex(8)..ByteIndex(9),
        }],
        ..AstPieces::default()
    };
    assert_ne!(token_pieces, expected_token);
    service.token(&mut token_pieces, Token::Ident, ByteIndex(8), ByteIndex(9));
    assert_eq!(token_pieces, expected_token);
}
