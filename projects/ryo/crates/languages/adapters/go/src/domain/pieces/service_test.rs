//! The `pieces` service's cases: the nodes and tokens found are kept in the order of the file, and a string keeps its source span.

use super::interface::PieceOrderingServicePort as _;
use super::interface::PiecesServicePort as _;
use super::types::AstPieces;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::grammar::interface::{GrammarServicePort, GrammarSpanServicePort};
use crate::domain::grammar::types::Role;
use crate::domain::grammar::types::{ByteIndex, Concrete, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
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

/// Read raw parser limits for return types that need no Go-specific adjustment.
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
        self.grammar.raw(tree, at).start
    }

    fn ending(&self, tree: &Concrete<'_>, at: Index) -> ByteIndex {
        self.read_end.store(true, Ordering::Relaxed);
        self.grammar.raw(tree, at).end
    }
}

/// Place a field directly over each result using the selected span reader.
fn check_results(spans: impl GrammarSpanServicePort + Clone + Send + Sync) {
    let writer = super::factory::new(QuietKit, spans);
    for (source, start, end) in [
        ("package p\nfunc f() int {return 1}\n", 19, 22),
        ("package p\nfunc goLong() string {return \"\"}\n", 24, 30),
    ] {
        let Some(tree) = crate::outbound::syntax::fixtures::library::concreted(source) else {
            panic!("expected a parsed function")
        };
        let Some(at) = tree
            .nodes
            .iter()
            .position(|node| node.role == Some(Role::Result))
            .and_then(|at| u32::try_from(at).ok())
        else {
            panic!("expected an indexed function result in {source}")
        };
        let mut pieces = AstPieces::default();
        writer.over(&mut pieces, &tree, Node::Field, Index(at));
        assert_eq!(
            pieces.nodes,
            [super::types::Placed {
                kind: Node::Field,
                start: ByteIndex(start),
                end: ByteIndex(end),
                order: super::types::PieceOrder(0)
            }]
        );
    }
}

#[test]
fn over_uses_both_selected_span_limits() {
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    check_results(grammar.clone());
    let read_start = AtomicBool::default();
    let read_end = AtomicBool::default();
    check_results(ResultSpans {
        grammar,
        read_start: &read_start,
        read_end: &read_end,
    });
    assert!(read_start.load(Ordering::Relaxed));
    assert!(read_end.load(Ordering::Relaxed));
}
