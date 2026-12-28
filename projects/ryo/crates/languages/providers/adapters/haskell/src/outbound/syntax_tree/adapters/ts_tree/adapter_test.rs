//! O(1) `semantic_edge` and shared `LexicalScopeServicePort` verification for `ts_tree`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::node::factory as node_factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeLookup, SemanticEdge};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance, SyntaxProperty};

#[derive(Default)]
struct EdgeConsumer {
    param_decls: usize,
    shadows: usize,
    fn_decls: usize,
}

struct EdgeWalk<'a, T>(&'a mut EdgeConsumer, &'a T);

impl<'a, T> From<(&'a mut EdgeConsumer, &'a T)> for EdgeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut EdgeConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for EdgeConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = EdgeWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T> TreeWalkServicePort for EdgeWalk<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let var_kind = syntax_types::kind_bits(Kind::Node(Node::Variable));
        let bind_kind = syntax_types::kind_bits(Kind::Node(Node::Bind));
        let fn_kind = syntax_types::kind_bits(Kind::Node(Node::Function));
        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();

        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind == var_kind {
                let name = self.1.fact(node, SyntaxProperty::StaticName)?;
                let access = self.1.fact(node, SyntaxProperty::BindingAccess)?;
                if name == SyntaxValue::Text("x".into())
                    && access == SyntaxValue::BindingAccess(BindingAccess::Read)
                {
                    let mut ancs = Vec::new();
                    if let NodeLookup::Found(decl) = self.1.semantic_edge_with_ancestors(
                        node,
                        SemanticEdge::Declaration,
                        &mut ancs,
                    ) {
                        assert_eq!(self.1.node(decl).kind, var_kind);
                        assert!(ancs.first().copied() == Some(self.1.root()));
                        self.0.param_decls += 1;
                    }
                }
                if name == SyntaxValue::Text("x".into())
                    && access == SyntaxValue::BindingAccess(BindingAccess::Declaration)
                {
                    let mut ancs = Vec::new();
                    if let NodeLookup::Found(outer) =
                        self.1
                            .semantic_edge_with_ancestors(node, SemanticEdge::Shadowed, &mut ancs)
                    {
                        assert_eq!(self.1.node(outer).kind, bind_kind);
                        assert!(ancs.first().copied() == Some(self.1.root()));
                        self.0.shadows += 1;
                    }
                }
                if name == SyntaxValue::Text("inc".into())
                    && access == SyntaxValue::BindingAccess(BindingAccess::Read)
                    && let NodeLookup::Found(decl) =
                        self.1.semantic_edge(node, SemanticEdge::Declaration)
                {
                    assert_eq!(self.1.node(decl).kind, fn_kind);
                    self.0.fn_decls += 1;
                }
            }
            children.clear();
            self.1.children(node, &mut children);
            for child in children.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

fn open_outbound<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(file, source)
}

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

fn run_semantic_edges() -> Result<Value, Failure> {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
        lexical_scope_factory::new,
    );
    let mut storage = adapter.storage();
    let mut consumer = EdgeConsumer::default();
    let src = b"module Demo where\nx = 1\ninc x = x\nmain = inc 2\n";
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("Demo.hs"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_ne!(consumer.param_decls, 0);
    assert_ne!(consumer.shadows, 0);
    assert_ne!(consumer.fn_decls, 0);
    Ok("edges_ok")
}

struct WsPresenceConsumer(Flag);
struct WsPresenceWalk<'a, T>(&'a mut WsPresenceConsumer, &'a T);

impl<'a, T> From<(&'a mut WsPresenceConsumer, &'a T)> for WsPresenceWalk<'a, T> {
    fn from((consumer, tree): (&'a mut WsPresenceConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for WsPresenceConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = WsPresenceWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for WsPresenceWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ws = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        self.0.0 = self.1.has_token_kind(ws);
        Ok(())
    }
}

fn open_with_tokens<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(file, source)
}

fn run_whitespace_presence_mask() -> Result<Value, Failure> {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
        lexical_scope_factory::new,
    );
    let mut storage = adapter.storage();
    let mut tight = WsPresenceConsumer(Flag::Raised);
    assert_eq!(
        open_with_tokens(
            &adapter,
            &mut tight,
            &mut storage,
            NameText::from("T.hs"),
            ByteSlice::from(b"x=1".as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(tight.0, Flag::Lowered);
    let mut spaced = WsPresenceConsumer(Flag::Lowered);
    assert_eq!(
        open_with_tokens(
            &adapter,
            &mut spaced,
            &mut storage,
            NameText::from("S.hs"),
            ByteSlice::from(b"x = 1".as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(spaced.0, Flag::Raised);
    Ok("ws_ok")
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("semantic_edges_resolve_declarations_and_shadowing_in_haskell"),
        word: Word::Succeeds,
        input: || run_semantic_edges,
        expect: Expect::Value("edges_ok"),
    },
    Case {
        name: CaseName("whitespace_token_presence_tracks_actual_gaps_in_haskell"),
        word: Word::Succeeds,
        input: || run_whitespace_presence_mask,
        expect: Expect::Value("ws_ok"),
    },
];

fn subject(run: Input) -> Result<Value, Failure> {
    run()
}

#[test]
fn succeeds() {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
        lexical_scope_factory::new,
    );
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn capabilities_declare_verbatim_or_backslash_escaped_static_names() {
    use ryo_language::walk::concepts::syntax_tree_provider::interface::{
        RawNameNormalization, SyntaxTreeProviderServicePort as _,
    };

    let provider = crate::factory::new(QuietKit, Settings::latest());
    assert_eq!(
        provider.capabilities().static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
}
