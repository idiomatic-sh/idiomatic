//! Unit tests for the public `ryo_elixir` factory, grammar vocabulary, syntax facts, and policy port.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeLookup, SemanticEdge, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, KindBits, NameText, Offset, SuppressionKind, SyntaxAcceptance, SyntaxProperty,
};

/// Consumer that checks root kind, node visits, comments, qualified names, and semantic edges.
struct InspectConsumer {
    root_kind: Option<u16>,
    visited_nodes: usize,
    comment_count: usize,
    qualified_hits: Vec<String>,
    decl_edges: usize,
    shadow_edges: usize,
    fail: bool,
}

struct InspectWalk<'a, T>(&'a mut InspectConsumer, &'a T);

impl<'a, T> From<(&'a mut InspectConsumer, &'a T)> for InspectWalk<'a, T> {
    fn from((consumer, tree): (&'a mut InspectConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct CountingVisitor<'a, T> {
    tree: &'a T,
    visited: usize,
    qualified: Vec<String>,
    decl_edges: usize,
    shadow_edges: usize,
}

impl<T> PreorderVisitorServicePort<T::Node> for CountingVisitor<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, _: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.visited += 1_usize;
        if let Ok(SyntaxValue::Text(qname)) = self.tree.fact(node, SyntaxProperty::QualifiedName) {
            self.qualified.push(qname.as_str().to_owned());
        }
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: T::Node,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, _: NodeFacts) -> Result<(), WalkError> {
        self.visited += 1_usize;
        if let Ok(SyntaxValue::Text(qname)) = self.tree.fact(node, SyntaxProperty::QualifiedName) {
            self.qualified.push(qname.as_str().to_owned());
        }
        let mut ancestors = Vec::new();
        if matches!(
            self.tree
                .semantic_edge_with_ancestors(node, SemanticEdge::Declaration, &mut ancestors),
            NodeLookup::Found(_)
        ) {
            self.decl_edges += 1_usize;
        }
        let mut shadow_ancestors = Vec::new();
        if matches!(
            self.tree.semantic_edge_with_ancestors(
                node,
                SemanticEdge::Shadowed,
                &mut shadow_ancestors
            ),
            NodeLookup::Found(_)
        ) {
            self.shadow_edges += 1_usize;
        }
        Ok(())
    }
}

impl TreeConsumerServicePort for InspectConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InspectWalk<'a, T>
    where
        Self: 'a;
}

impl<T> TreeWalkServicePort for InspectWalk<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        if self.0.fail {
            return Err(WalkError::Library);
        }
        self.0.root_kind = Some(self.1.node(self.1.root()).kind.0);
        self.0.comment_count = self.1.comments().len();
        let mut visitor = CountingVisitor {
            tree: self.1,
            visited: 0_usize,
            qualified: Vec::new(),
            decl_edges: 0_usize,
            shadow_edges: 0_usize,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        self.0.visited_nodes = visitor.visited;
        self.0.qualified_hits = visitor.qualified;
        self.0.decl_edges = visitor.decl_edges;
        self.0.shadow_edges = visitor.shadow_edges;
        Ok(())
    }
}

fn open_with<P>(
    provider: &P,
    file: &str,
    source: &[u8],
    consumer: &mut InspectConsumer,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut session = P::Session::from((provider, consumer, &mut storage));
    session.open_tree(NameText::from(file), ByteSlice::from(source))
}

fn check_policy<P>(provider: &P) -> Disposition
where
    P: PolicyServicePort,
{
    let mut facts = P::Facts::default();
    provider.prepare(ByteSlice::from(b"x = 1\n".as_slice()), &[], &mut facts);
    provider.decide(
        &facts,
        SuppressionRequest {
            kind: SuppressionKind::Attributes,
            argument: NameText::from("unused"),
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(5_u32),
            },
        },
    )
}

fn factory_constructs_cloneable_provider_and_parses_module() -> Result<(), WalkError> {
    let sample = concat!(
        "# module comment\n",
        "defmodule MyApp.Sample do\n",
        "  alias MyApp.Accounts.{User, Admin}\n",
        "  alias MyApp.Billing, as: Bill\n",
        "  def run(val) do\n",
        "    # inner comment\n",
        "    fun = fn val -> Bill.charge(val) end\n",
        "    User.fetch(fun.(val))\n",
        "  end\n",
        "end\n",
    );
    let provider = crate::factory::new(QuietKit);
    let cloned = provider.clone();
    let grammar = cloned.grammar();
    assert_eq!(
        grammar.roots,
        vec![NameText::from("source")],
        "root must be source"
    );
    assert_ne!(
        grammar.kinds.0.len(),
        0_usize,
        "kind vocabulary must be non-empty"
    );
    assert_eq!(
        grammar.fields.0.len(),
        10_usize,
        "field vocabulary must match tree-sitter-elixir"
    );
    assert_ne!(
        grammar.fixed.0.len(),
        0_usize,
        "fixed vocabulary must be non-empty"
    );

    for file in ["sample.ex", "sample_test.exs"] {
        let mut consumer = InspectConsumer {
            root_kind: None,
            visited_nodes: 0_usize,
            comment_count: 0_usize,
            qualified_hits: Vec::new(),
            decl_edges: 0_usize,
            shadow_edges: 0_usize,
            fail: false,
        };
        let accepted = open_with(&cloned, file, sample.as_bytes(), &mut consumer)?;
        assert_eq!(
            accepted,
            SyntaxAcceptance::Accepted,
            "valid Elixir module must be accepted"
        );
        assert_eq!(
            consumer.root_kind,
            Some(0_u16),
            "root kind must be Node::Source (0)"
        );
        assert!(
            consumer.visited_nodes > 15_usize,
            "preorder walk must visit AST nodes"
        );
        assert_eq!(
            consumer.comment_count, 2_usize,
            "both line comments must be exposed"
        );
        assert!(
            consumer
                .qualified_hits
                .iter()
                .any(|name| name == "MyApp.Billing.charge"),
            "explicit alias with as: must resolve"
        );
        assert!(
            consumer
                .qualified_hits
                .iter()
                .any(|name| name == "MyApp.Accounts.User.fetch"),
            "multi-alias must resolve"
        );
        assert!(
            consumer.decl_edges > 0_usize,
            "lexical scope must resolve Declaration edges"
        );
        assert!(
            consumer.shadow_edges > 0_usize,
            "inner fn parameter shadowing outer val must resolve Shadowed edge"
        );
    }
    Ok(())
}

fn syntax_error_is_rejected() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit);
    let mut consumer = InspectConsumer {
        root_kind: None,
        visited_nodes: 0_usize,
        comment_count: 0_usize,
        qualified_hits: Vec::new(),
        decl_edges: 0_usize,
        shadow_edges: 0_usize,
        fail: false,
    };
    let accepted = open_with(
        &provider,
        "bad.ex",
        b"defmodule Bad do\n  def foo(\n",
        &mut consumer,
    )?;
    assert_eq!(
        accepted,
        SyntaxAcceptance::Rejected,
        "malformed Elixir must be rejected"
    );
    Ok(())
}

fn policy_publishes_all_attribute_requests() {
    let provider = crate::factory::new(QuietKit);
    assert_eq!(
        check_policy(&provider),
        Disposition::Publish,
        "attribute policy must publish"
    );
}

fn consumer_error_propagates_through_session() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit);
    let mut consumer = InspectConsumer {
        root_kind: None,
        visited_nodes: 0_usize,
        comment_count: 0_usize,
        qualified_hits: Vec::new(),
        decl_edges: 0_usize,
        shadow_edges: 0_usize,
        fail: true,
    };
    let accepted = open_with(&provider, "ok.ex", b"x = 1\n", &mut consumer)?;
    assert_eq!(
        accepted,
        SyntaxAcceptance::Accepted,
        "consumer failure should have returned Err before accepting"
    );
    Ok(())
}

#[derive(Clone, Copy)]
enum Input {
    Factory,
    SyntaxError,
    Policy,
    ConsumerFailure,
}

type Value = ();
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("factory_constructs_cloneable_provider_and_parses_module"),
        word: Word::Succeeds,
        input: || Input::Factory,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("syntax_error_is_rejected"),
        word: Word::Succeeds,
        input: || Input::SyntaxError,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("policy_publishes_all_attribute_requests"),
        word: Word::Succeeds,
        input: || Input::Policy,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("consumer_error_propagates_through_session"),
        word: Word::Refuses,
        input: || Input::ConsumerFailure,
        expect: Expect::Error(WalkError::Library),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Factory => factory_constructs_cloneable_provider_and_parses_module(),
        Input::SyntaxError => syntax_error_is_rejected(),
        Input::Policy => {
            policy_publishes_all_attribute_requests();
            Ok(())
        }
        Input::ConsumerFailure => consumer_error_propagates_through_session(),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn provider_invariants() {
    use ryo_language::walk::concepts::syntax_tree_provider::contract::{
        ProviderContractSpec, check_provider_invariants,
    };
    let provider = crate::factory::new(QuietKit);
    check_provider_invariants(
        &provider,
        ProviderContractSpec {
            file: "demo.ex",
            tiny: "defmodule A do end\n",
            prefix: "defmodule Demo do\n  def run do\n",
            unit: "    # note\n    x = 42\n",
            separator: "\n",
            suffix: "    x\n  end\nend\n",
        },
    );
}
