//! The `pieces` service's cases: the nodes and tokens found are kept in the order of the file, and a string keeps its source span.

use super::interface::PieceOrderingServicePort as _;
use super::interface::PiecesServicePort as _;
use super::types::AstPieces;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::grammar::types::{ByteIndex, Concrete, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use std::sync::atomic::Ordering;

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
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName(
            "nodes_are_ordered_by_where_they_start_then_by_how_far_they_reach_then_by_when_they_were_found",
        ),
        word: Word::Succeeds,
        input: || Finding::Nodes,
        expect: Expect::Value(
            "FuncDecl 0..9, FuncType 0..8, FieldList 4..8, Field 5..7, Ident 5..7",
        ),
    },
    Case {
        name: CaseName("a_string_keeps_its_source_span_before_the_operator"),
        word: Word::Succeeds,
        input: || Finding::Strings,
        expect: Expect::Value("String 0..3, Add 3..4"),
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
    Box::leak(answer(finding).into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Read the parser's literal spans for simple unparenthesized return types.
#[derive(Clone)]
struct ResultSpans<'a> {
    /// Both limits must come from the injected reader for every result node.
    reads: &'a std::sync::atomic::AtomicUsize,
}

impl crate::domain::grammar::interface::GrammarSpanServicePort for ResultSpans<'_> {
    fn start(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        let _previous = self.reads.fetch_add(1, Ordering::Relaxed);
        tree.nodes[usize::try_from(at.0).unwrap_or(usize::MAX)].start
    }

    fn ending(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        let _previous = self.reads.fetch_add(1, Ordering::Relaxed);
        tree.nodes[usize::try_from(at.0).unwrap_or(usize::MAX)].end
    }
}

/// Exercise the nested declaration writer through the worker's discovery pass.
fn check_results(
    spans: impl crate::domain::grammar::interface::GrammarSpanServicePort + Clone + Send + Sync,
) {
    use crate::domain::tree_shapes::interface::TreeShapesServicePort as _;
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    let writer = super::factory::new(QuietKit, spans);
    let shapes = crate::factory::tree_shapes(QuietKit, grammar, writer);
    let mut pending = Vec::new();
    for (source, start, end) in [
        ("package p\nfunc f() int {return 1}\n", 19, 22),
        ("package p\nfunc goLong() string {return \"\"}\n", 24, 30),
    ] {
        let Some(tree) = crate::outbound::syntax::fixtures::library::concreted(source) else {
            panic!("expected a parsed function")
        };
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
    }
}

#[test]
fn discovery_reuses_the_selected_result_spans() {
    let reads = std::sync::atomic::AtomicUsize::default();
    check_results(crate::domain::grammar::factory::new(QuietKit));
    check_results(ResultSpans { reads: &reads });
    assert_eq!(reads.load(Ordering::Relaxed), 8);
}
