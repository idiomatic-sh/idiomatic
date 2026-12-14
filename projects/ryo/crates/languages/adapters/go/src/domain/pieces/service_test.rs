//! The `pieces` service's cases: the nodes and tokens found are kept in the order of the file, and a string keeps its source span.

use super::interface::PieceOrderingServicePort as _;
mod ordering;
use super::interface::PiecesServicePort;
use super::types::AstPieces;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::grammar::interface::{GrammarServicePort, GrammarSpanServicePort};
use crate::domain::grammar::types::{ByteIndex, Concrete, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::domain::tree_shapes::interface::TreeShapesServicePort as _;
use crate::fixtures::contract::QuietKit;
use std::sync::atomic::{AtomicBool, Ordering};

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
type Value = std::borrow::Cow<'static, str>;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName(
            "nodes_are_ordered_by_where_they_start_then_by_how_far_they_reach_then_by_when_they_were_found",
        ),
        word: Word::Succeeds,
        input: || Finding::Nodes,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "FuncDecl 0..9, FuncType 0..8, FieldList 4..8, Field 5..7, Ident 5..7",
        )),
    },
    Case {
        name: CaseName("a_string_keeps_its_source_span_before_the_operator"),
        word: Word::Succeeds,
        input: || Finding::Strings,
        expect: Expect::Value(std::borrow::Cow::Borrowed("String 0..3, Add 3..4")),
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
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Observe the selected grammar without changing its source positions.
#[derive(Clone)]
struct ResultSpans<'a, G> {
    /// Worker navigation over the parsed fixture.
    grammar: G,
    /// Observes requests for the opening boundary.
    read_start: &'a AtomicBool,
    /// Observes requests for the closing boundary.
    read_end: &'a AtomicBool,
}

impl<G: GrammarServicePort> GrammarSpanServicePort for ResultSpans<'_, G> {
    fn start(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.read_start.store(true, Ordering::Relaxed);
        self.grammar.start(tree, at)
    }

    fn ending(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.read_end.store(true, Ordering::Relaxed);
        self.grammar.ending(tree, at)
    }
}

/// The writer and the declaration reader receive the same worker grammar.
fn discovery_uses_the_selected_result_spans() {
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    let read_start = AtomicBool::default();
    let read_end = AtomicBool::default();
    let (shapes, _) = crate::factory::tree_shapes(QuietKit, grammar, |kit, selected| {
        super::factory::new(
            kit,
            ResultSpans {
                grammar: selected,
                read_start: &read_start,
                read_end: &read_end,
            },
        )
    });
    let mut pending = Vec::new();
    for (source, start, end) in [
        ("package p\nfunc f() int {return 1}\n", 19, 22),
        ("package p\nfunc goLong() string {return \"\"}\n", 24, 30),
    ] {
        let (tree, _) = crate::fixtures::found::construct(
            source,
            crate::domain::grammar::types::GrammarForm::Function,
        );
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
            [(Node::FieldList, start, end), (Node::Field, start, end)]
        );
        assert!(read_start.swap(false, Ordering::Relaxed));
        assert!(read_end.swap(false, Ordering::Relaxed));
    }
}

/// Check writes into an initially empty syntax table.
fn check(service: &impl PiecesServicePort) {
    use crate::domain::grammar::types::GrammarForm;
    use crate::fixtures::found::{construct, placed};
    let (tree, at) = construct("package p\n", GrammarForm::Name);

    let mut over_pieces = AstPieces::default();
    let expected_over = placed(&[(Node::Ident, 8, 9)]);
    assert_ne!(over_pieces, expected_over);
    service.over(&mut over_pieces, &tree, Node::Ident, at);
    assert_eq!(over_pieces, expected_over);

    let mut node_pieces = AstPieces::default();
    let expected_node = placed(&[(Node::Field, 3, 9)]);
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
