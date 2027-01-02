//! Unit tests for the public `ryo_python` factory, settings, and grammar vocabulary.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::settings::{Settings, TargetVersion};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeList, SyntaxTokenList, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as contract, ProviderContractSpec,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, KindBits, NameText, SyntaxAcceptance};
use std::collections::{BTreeMap, BTreeSet};

/// Consumer that checks the root node kind of a parsed Python module.
struct RootConsumer {
    root_kind: Option<u16>,
    fail: bool,
}

struct RootWalk<'a, T>(&'a mut RootConsumer, &'a T);

impl<'a, T> From<(&'a mut RootConsumer, &'a T)> for RootWalk<'a, T> {
    fn from((consumer, tree): (&'a mut RootConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for RootConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RootWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for RootWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        if self.0.fail {
            return Err(WalkError::Library);
        }
        self.0.root_kind = Some(self.1.node(self.1.root()).kind.0);
        Ok(())
    }
}

fn open_with<P>(provider: &P, consumer: &mut RootConsumer) -> Result<SyntaxAcceptance, WalkError>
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
    session.open_tree(
        NameText::from("sample.py"),
        ByteSlice::from(b"def f():\n    return 1\n".as_slice()),
    )
}

fn factory_constructs_cloneable_provider_and_parses_module() -> Result<(), WalkError> {
    for settings in [Settings::latest(), Settings::new(TargetVersion::Py312)] {
        let provider = crate::factory::new(QuietKit, settings);
        let cloned = provider.clone();
        let grammar = cloned.grammar();
        assert_eq!(grammar.roots, vec![NameText::from("module")]);
        assert_ne!(grammar.kinds.0.len(), 0);
        assert_eq!(grammar.fields.0.len(), 70_usize);
        assert_ne!(grammar.fixed.0.len(), 0);

        let mut consumer = RootConsumer {
            root_kind: None,
            fail: false,
        };
        let accepted = open_with(&cloned, &mut consumer)?;
        assert_eq!(accepted, SyntaxAcceptance::Accepted);
        assert_eq!(consumer.root_kind, Some(0_u16));
    }
    Ok(())
}

fn consumer_error_propagates_through_session() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    let mut consumer = RootConsumer {
        root_kind: None,
        fail: true,
    };
    let _accepted = open_with(&provider, &mut consumer)?;
    Ok(())
}

#[derive(Clone, Copy)]
enum Input {
    Factory,
    ConsumerFailure,
    ProviderInvariants,
    DeepNestingProbe,
    GrammarClosureSoundness,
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
        name: CaseName("consumer_error_propagates_through_session"),
        word: Word::Refuses,
        input: || Input::ConsumerFailure,
        expect: Expect::Error(WalkError::Library),
    },
    Case {
        name: CaseName("provider_invariants"),
        word: Word::Succeeds,
        input: || Input::ProviderInvariants,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("provider_deep_nesting_probe"),
        word: Word::Succeeds,
        input: || Input::DeepNestingProbe,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("grammar_closure_soundness"),
        word: Word::Succeeds,
        input: || Input::GrammarClosureSoundness,
        expect: Expect::Value(()),
    },
];

fn run_provider_invariants() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    contract::check_provider_invariants(
        &provider,
        ProviderContractSpec {
            file: "app.py",
            tiny: "x = 1\n",
            prefix: "",
            unit: "# note\nx = [1, 2, 3]\ny = len(x)\n",
            separator: "\n",
            suffix: "",
        },
    );
    Ok(())
}

fn run_deep_nesting_probe() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    let depth = 65_536_usize;
    let mut source = String::with_capacity(depth.saturating_mul(2_usize).saturating_add(16_usize));
    source.push_str("x = ");
    for _ in 0_usize..depth {
        source.push('(');
    }
    source.push('1');
    for _ in 0_usize..depth {
        source.push(')');
    }
    source.push('\n');
    contract::check_deep_nesting_probe(
        &provider,
        NameText::from("deep.py"),
        ByteSlice::from(source.as_bytes()),
    );
    Ok(())
}

struct ClosureAuditConsumer {
    allowed_children: BTreeMap<u16, BTreeSet<u16>>,
    kind_names: Vec<String>,
    violations: Vec<String>,
}

struct ClosureAuditWalk<'a, T>(&'a mut ClosureAuditConsumer, &'a T);

impl<'a, T> From<(&'a mut ClosureAuditConsumer, &'a T)> for ClosureAuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ClosureAuditConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ClosureAuditConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = ClosureAuditWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

struct ClosureAuditVisitor<'a, T: SyntaxTreeServicePort> {
    consumer: &'a mut ClosureAuditConsumer,
    tree: &'a T,
    toks: SyntaxTokenList,
    kids: NodeList<T::Node>,
}

impl<T: SyntaxTreeServicePort> ClosureAuditVisitor<'_, T> {
    fn audit_node(&mut self, node: T::Node, facts: NodeFacts) {
        let owner = facts.kind.0;
        let Some(allowed) = self.consumer.allowed_children.get(&owner) else {
            return;
        };
        self.toks.0.clear();
        self.tree.tokens(node, TokenSelection::All, &mut self.toks);
        for tok in &self.toks.0 {
            if !allowed.contains(&tok.kind.0) {
                let owner_name = self
                    .consumer
                    .kind_names
                    .get(usize::from(owner))
                    .map_or("?", String::as_str);
                let tok_name = self
                    .consumer
                    .kind_names
                    .get(usize::from(tok.kind.0))
                    .map_or("?", String::as_str);
                self.consumer.violations.push(format!(
                    "token {tok_name} ({}) missing from grammar closure of {owner_name} ({owner})",
                    tok.kind.0
                ));
            }
        }
        self.kids.0.clear();
        self.tree.children(node, &mut self.kids);
        for &child in &self.kids.0 {
            let child_kind = self.tree.node(child).kind.0;
            if !allowed.contains(&child_kind) {
                let owner_name = self
                    .consumer
                    .kind_names
                    .get(usize::from(owner))
                    .map_or("?", String::as_str);
                let child_name = self
                    .consumer
                    .kind_names
                    .get(usize::from(child_kind))
                    .map_or("?", String::as_str);
                self.consumer.violations.push(format!(
                    "child {child_name} ({child_kind}) missing from grammar closure of {owner_name} ({owner})"
                ));
            }
        }
    }
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for ClosureAuditVisitor<'_, T> {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.audit_node(node, facts);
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
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.audit_node(node, facts);
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ClosureAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = ClosureAuditVisitor {
            consumer: self.0,
            tree: self.1,
            toks: SyntaxTokenList(Vec::new()),
            kids: NodeList(Vec::new()),
        };
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

fn run_grammar_closure_soundness() -> Result<(), WalkError> {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    let vocab = provider.grammar();
    let allowed_children: BTreeMap<u16, BTreeSet<u16>> = vocab
        .grammar
        .iter()
        .map(|row| (row.root, row.children.iter().copied().collect()))
        .collect();
    let kind_names: Vec<String> = vocab
        .kinds
        .0
        .iter()
        .map(|name| <&str>::from(*name).to_owned())
        .collect();
    let snippets: &[(&str, &str)] = &[
        (
            "rich_module.py",
            concat!(
                "from a.b import *\n",
                "from pkg.sub import (x as y, z)\n",
                "import a.b as c, d.e\n",
                "def outer(arg: \"list[int]\" = (1, 2)) -> None:\n",
                "    global g1, g2\n",
                "    x = ((1))\n",
                "    y = (x)\n",
                "    def inner():\n",
                "        nonlocal x\n",
                "        for i in range(3):\n",
                "            if i == 0:\n",
                "                continue\n",
                "            break\n",
                "        match arg:\n",
                "            case [first, *rest]:\n",
                "                pass;\n",
                "            case None | True | False:\n",
                "                s = f\"hi {first!r}\" + b\"bytes\" + \"plain\"\n",
                "    return (y)\n",
                "if True:\n",
                "    pass",
            ),
        ),
        ("eof_str.py", "x = \"hello\""),
        ("eof_bytes.py", "x = b\"hello\""),
        ("eof_import.py", "import a.b as c"),
        ("eof_global.py", "global g"),
        (
            "eof_nonlocal.py",
            "def f():\n    x = 1\n    def g():\n        nonlocal x",
        ),
        ("eof_name.py", "x"),
        (
            "eof_match_cases.py",
            "match v:\n    case (None):\n        pass\n    case [*_]:\n        pass",
        ),
    ];
    let mut consumer = ClosureAuditConsumer {
        allowed_children,
        kind_names,
        violations: Vec::new(),
    };
    for &(file_name, source) in snippets {
        let accepted = open_audit(&provider, file_name, source.as_bytes(), &mut consumer)?;
        assert_eq!(accepted, SyntaxAcceptance::Accepted, "parse {file_name}");
    }
    assert!(
        consumer.violations.is_empty(),
        "grammar closure missing emitted children/tokens:\n{}",
        consumer.violations.join("\n")
    );
    Ok(())
}

fn open_audit<P: SyntaxTreeProviderServicePort>(
    provider: &P,
    file_name: &str,
    source: &[u8],
    consumer: &mut ClosureAuditConsumer,
) -> Result<SyntaxAcceptance, WalkError> {
    let mut storage = provider.storage();
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer,
            storage: &mut storage,
        },
    ));
    session.open_tree(NameText::from(file_name), ByteSlice::from(source))
}

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::Factory => factory_constructs_cloneable_provider_and_parses_module(),
        Input::ConsumerFailure => consumer_error_propagates_through_session(),
        Input::ProviderInvariants => run_provider_invariants(),
        Input::DeepNestingProbe => run_deep_nesting_probe(),
        Input::GrammarClosureSoundness => run_grammar_closure_soundness(),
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
