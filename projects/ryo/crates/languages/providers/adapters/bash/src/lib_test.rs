//! Unit tests for the public `ryo_bash` factory, grammar vocabulary, and syntax facts.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::settings::{Settings, Version};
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
    /// Observed root kind code.
    root_kind: Option<u16>,
    /// Count of visited AST nodes.
    visited_nodes: usize,
    /// Count of observed comments.
    comment_count: usize,
    /// Collected `StaticName` strings.
    static_names: Vec<String>,
    /// Collected `NumericValue` integers.
    numbers: Vec<i64>,
    /// Whether to return a simulated consumer error.
    fail: bool,
}

/// Borrowed walk session pairing `InspectConsumer` with a syntax tree.
struct InspectWalk<'a, T>(&'a mut InspectConsumer, &'a T);

impl<'a, T> From<(&'a mut InspectConsumer, &'a T)> for InspectWalk<'a, T> {
    fn from((consumer, tree): (&'a mut InspectConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

/// Preorder visitor collecting node counts and pure Bash facts.
struct CountingVisitor<'a, T: SyntaxTreeServicePort> {
    /// Borrowed syntax tree.
    tree: &'a T,
    /// Count of visited nodes.
    visited: usize,
    /// Observed static names.
    static_names: Vec<String>,
    /// Observed numeric values.
    numbers: Vec<i64>,
    /// Most recently left node.
    last_left: Option<T::Node>,
}

impl<T> PreorderVisitorServicePort<T::Node> for CountingVisitor<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn interest(&self, kind: KindBits) -> NodeInterest {
        let KindBits(_) = kind;
        NodeInterest::Visit
    }

    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        let KindBits(_) = kind;
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let NodeFacts { .. } = facts;
        self.visited += 1_usize;
        if let Ok(SyntaxValue::Text(name)) = self.tree.fact(node, SyntaxProperty::StaticName) {
            self.static_names.push(name.as_str().to_owned());
        }
        if let Ok(SyntaxValue::Number(num)) = self.tree.fact(node, SyntaxProperty::NumericValue) {
            self.numbers.push(i64::from(num));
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

    fn leave(&mut self, node: T::Node) {
        self.last_left = Some(node);
    }

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let NodeFacts { .. } = facts;
        self.visited += 1_usize;
        if let Ok(SyntaxValue::Text(name)) = self.tree.fact(node, SyntaxProperty::StaticName) {
            self.static_names.push(name.as_str().to_owned());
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
            static_names: Vec::new(),
            numbers: Vec::new(),
            last_left: None,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        assert!(
            visitor.last_left.is_some(),
            "preorder walk must leave at least the root node"
        );
        self.0.visited_nodes = visitor.visited;
        self.0.static_names = visitor.static_names;
        self.0.numbers = visitor.numbers;
        Ok(())
    }
}

/// Open a Bash source buffer through `provider`.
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
    session.open_tree(NameText::from("script.sh"), ByteSlice::from(source))
}

/// Verify provider construction, grammar vocabulary, comments, and pure facts.
fn factory_constructs_cloneable_provider_and_parses_script() -> Result<(), WalkError> {
    let sample = b"#!/usr/bin/env bash\n# greeting comment\nfoo=42\ngreet() {\n  local name=\"$1\"\n  echo \"$name\" \"$foo\"\n}\ngreet world\n";
    for settings in [Settings::latest(), Settings::new(Version::Bash4)] {
        let provider = crate::factory::new(
            QuietKit,
            settings,
        );
        let cloned = provider.clone();
        let grammar = cloned.grammar();
        assert_eq!(
            grammar.roots,
            vec![NameText::from("program")],
            "root must be program"
        );
        assert_ne!(
            grammar.kinds.0.len(),
            0_usize,
            "kind vocabulary must be non-empty"
        );
        assert_eq!(
            grammar.fields.0.len(),
            20_usize,
            "field vocabulary must match Bash grammar"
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
            static_names: Vec::new(),
            numbers: Vec::new(),
            fail: false,
        };
        let accepted = open_with(&cloned, sample, &mut consumer)?;
        assert_eq!(
            accepted,
            SyntaxAcceptance::Accepted,
            "valid script must be accepted"
        );
        assert_eq!(
            consumer.root_kind,
            Some(0_u16),
            "root kind must be Node::Program (0)"
        );
        assert!(
            consumer.visited_nodes > 10_usize,
            "preorder walk must visit AST nodes"
        );
        assert_eq!(
            consumer.comment_count, 2_usize,
            "shebang and line comment must be exposed"
        );
        assert!(
            consumer.static_names.iter().any(|name| name == "greet"),
            "function name must be exposed via StaticName"
        );
        assert!(
            consumer.numbers.contains(&42_i64),
            "numeric literal must be decoded via NumericValue"
        );
    }
    Ok(())
}

/// Verify malformed Bash syntax is rejected cleanly.
fn syntax_error_is_rejected() -> Result<(), WalkError> {
    let provider = crate::factory::new(
        QuietKit,
        Settings::latest(),
    );
    let mut consumer = InspectConsumer {
        root_kind: None,
        visited_nodes: 0_usize,
        comment_count: 0_usize,
        static_names: Vec::new(),
        numbers: Vec::new(),
        fail: false,
    };
    let accepted = open_with(
        &provider,
        b"if true; then\n  echo unclosed\n",
        &mut consumer,
    )?;
    assert_eq!(
        accepted,
        SyntaxAcceptance::Rejected,
        "malformed Bash must be rejected"
    );
    Ok(())
}

/// Verify consumer errors propagate cleanly out of `open_tree`.
fn consumer_error_propagates_through_session() -> Result<(), WalkError> {
    let provider = crate::factory::new(
        QuietKit,
        Settings::latest(),
    );
    let mut consumer = InspectConsumer {
        root_kind: None,
        visited_nodes: 0_usize,
        comment_count: 0_usize,
        static_names: Vec::new(),
        numbers: Vec::new(),
        fail: true,
    };
    let accepted = open_with(&provider, b"echo hi\n", &mut consumer)?;
    assert_eq!(accepted, SyntaxAcceptance::Accepted, "unreachable on error");
    Ok(())
}

/// Test case selector for `lib_test`.
#[derive(Clone, Copy)]
enum Input {
    /// Factory and valid script walk.
    Factory,
    /// Malformed syntax rejection.
    SyntaxError,
    /// Public provider invariants and deep-nesting probe.
    ProviderInvariants,
    /// Consumer error propagation.
    ConsumerFailure,
}

/// Expected unit value.
type Value = ();
/// Expected error type.
type Failure = WalkError;

/// Declarative unit test table.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("factory_constructs_cloneable_provider_and_parses_script"),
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
        name: CaseName("provider_satisfies_invariants_and_deep_nesting"),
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

fn check_provider_invariants_case() -> Result<Value, Failure> {
    let provider = crate::factory::new(
        QuietKit,
        Settings::latest(),
    );
    provider_contract::check_provider_invariants(
        &provider,
        ProviderContractSpec {
            file: "script.sh",
            tiny: "echo ok\n",
            prefix: "#!/usr/bin/env bash\n",
            unit: "# note\nx=42\necho \"$x\"\n",
            separator: "\n",
            suffix: "",
        },
    );
    let depth = 8_000_usize;
    let mut deep = String::with_capacity(depth.saturating_mul(17_usize).saturating_add(16_usize));
    for _ in 0..depth {
        deep.push_str("if true; then\n");
    }
    deep.push_str("echo ok\n");
    for _ in 0..depth {
        deep.push_str("fi\n");
    }
    assert!(deep.len() >= 128_usize * 1024_usize);
    provider_contract::check_deep_nesting_probe(
        &provider,
        NameText::from("deep.sh"),
        ByteSlice::from(deep.as_bytes()),
    );
    Ok(())
}

/// Dispatch one table row.
fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Factory => factory_constructs_cloneable_provider_and_parses_script(),
        Input::SyntaxError => syntax_error_is_rejected(),
        Input::ProviderInvariants => check_provider_invariants_case(),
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
