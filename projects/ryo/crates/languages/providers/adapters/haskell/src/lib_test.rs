//! Unit tests for the public `ryo_haskell` factory, grammar vocabulary, and syntax facts.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::settings::{Edition, Settings};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as provider_contract, ProviderContractSpec,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Consumer that checks root kind, node visits, comments, and pure language facts.
struct InspectConsumer {
    root_kind: Option<u16>,
    visited_nodes: usize,
    comment_count: usize,
    qualified_hits: Vec<String>,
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
}

impl<T> PreorderVisitorServicePort<T::Node> for CountingVisitor<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, _facts: NodeFacts) -> Result<WalkDecision, WalkError> {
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

    fn leave(&mut self, _node: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, _facts: NodeFacts) -> Result<(), WalkError> {
        self.visited += 1_usize;
        if let Ok(SyntaxValue::Text(qname)) = self.tree.fact(node, SyntaxProperty::QualifiedName) {
            self.qualified.push(qname.as_str().to_owned());
        }
        Ok(())
    }
}

impl TreeConsumerServicePort for InspectConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InspectWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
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
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        self.0.visited_nodes = visitor.visited;
        self.0.qualified_hits = visitor.qualified;
        Ok(())
    }
}

fn open_with<P>(
    provider: &P,
    source: &[u8],
    consumer: &mut InspectConsumer,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer,
            storage: &mut storage,
        },
    ));
    session.open_tree(NameText::from("Sample.hs"), ByteSlice::from(source))
}

fn factory_constructs_cloneable_provider_and_parses_module() -> Result<(), WalkError> {
    let sample = b"{-# LANGUAGE OverloadedStrings #-}\nmodule Sample where\nimport qualified Data.List as L\n-- comment\nfoo xs = L.sort (map id xs)\n";
    for settings in [Settings::latest(), Settings::new(Edition::Ghc2021)] {
        let provider = crate::factory::new(
            QuietKit,
            settings,
        );
        let cloned = provider.clone();
        let grammar = cloned.grammar();
        assert_eq!(
            grammar.roots,
            vec![NameText::from("haskell")],
            "root must be haskell"
        );
        assert_ne!(
            grammar.kinds.0.len(),
            0_usize,
            "kind vocabulary must be non-empty"
        );
        assert_eq!(
            grammar.fields.0.len(),
            85_usize,
            "field vocabulary must cover all 85 Haskell grammar field roles"
        );
        assert_ne!(
            grammar.fixed.0.len(),
            0_usize,
            "fixed vocabulary must be non-empty"
        );

        let mut consumer = InspectConsumer {
            root_kind: None,
            visited_nodes: 0_usize,
            comment_count: 0_usize,
            qualified_hits: Vec::new(),
            fail: false,
        };
        let accepted = open_with(&cloned, sample, &mut consumer)?;
        assert_eq!(
            accepted,
            SyntaxAcceptance::Accepted,
            "valid module must be accepted"
        );
        assert_eq!(
            consumer.root_kind,
            Some(0_u16),
            "root kind must be Node::Haskell (0)"
        );
        assert!(
            consumer.visited_nodes > 10_usize,
            "preorder walk must visit AST nodes"
        );
        assert_eq!(
            consumer.comment_count, 2_usize,
            "pragma and line comment must be exposed"
        );
        assert!(
            consumer
                .qualified_hits
                .iter()
                .any(|name| name == "Data.List.sort"),
            "qualified import alias must resolve to canonical module"
        );
        assert!(
            consumer
                .qualified_hits
                .iter()
                .any(|name| name == "Prelude.map"),
            "unshadowed Prelude symbol must resolve"
        );
    }
    Ok(())
}

fn syntax_error_is_rejected() {
    let provider = crate::factory::new(
        QuietKit,
        Settings::latest(),
    );
    let mut consumer = InspectConsumer {
        root_kind: None,
        visited_nodes: 0_usize,
        comment_count: 0_usize,
        qualified_hits: Vec::new(),
        fail: false,
    };
    let result = open_with(&provider, b"module Bad where\nfoo = (\n", &mut consumer);
    assert_eq!(
        result,
        Err(WalkError::Rejected),
        "malformed Haskell must be rejected"
    );
}

fn consumer_error_propagates_through_session() -> Result<(), WalkError> {
    let provider = crate::factory::new(
        QuietKit,
        Settings::latest(),
    );
    let mut consumer = InspectConsumer {
        root_kind: None,
        visited_nodes: 0_usize,
        comment_count: 0_usize,
        qualified_hits: Vec::new(),
        fail: true,
    };
    let _accepted = open_with(&provider, b"x = 1\n", &mut consumer)?;
    Ok(())
}

fn check_provider_invariants_case() {
    let provider = crate::factory::new(
        QuietKit,
        Settings::latest(),
    );
    provider_contract::check_provider_invariants(
        &provider,
        ProviderContractSpec {
            file: "Main.hs",
            tiny: "module Main where\n",
            prefix: "module Main where\nmain :: IO ()\nmain = do\n",
            unit: "  -- note\n  let x = 42\n",
            separator: "\n",
            suffix: "  pure ()\n",
        },
    );
    let depth = 66_000_usize;
    let mut deep = String::with_capacity(depth.saturating_mul(2_usize).saturating_add(16_usize));
    deep.push_str("x = ");
    for _ in 0..depth {
        deep.push('(');
    }
    deep.push('1');
    for _ in 0..depth {
        deep.push(')');
    }
    deep.push('\n');
    assert!(deep.len() >= 128_usize * 1024_usize);
    provider_contract::check_deep_nesting_probe(
        &provider,
        NameText::from("Deep.hs"),
        ByteSlice::from(deep.as_bytes()),
    );
}

#[derive(Clone, Copy)]
enum Input {
    Factory,
    SyntaxError,
    ProviderInvariants,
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
        name: CaseName("provider_invariants_and_deep_nesting_probe_hold"),
        word: Word::Succeeds,
        input: || Input::ProviderInvariants,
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
        Input::SyntaxError => {
            syntax_error_is_rejected();
            Ok(())
        }
        Input::ProviderInvariants => {
            check_provider_invariants_case();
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
