//! O(1) `semantic_edge`, shared `LexicalScopeServicePort`, and parser correctness tests for `flat_tree`.

use super::schemas;
use super::types::{CommentSpan, FlatBashNode, FlatToken, OpToken, SourceText};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::factory as node_factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeLookup, SemanticEdge, SiblingEdges, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use std::thread::Builder as ThreadBuilder;
use strum::IntoEnumIterator as _;

#[derive(Default)]
struct EdgeConsumer {
    var_decls: usize,
    shadows: usize,
    func_decls: usize,
}

struct EdgeWalk<'a, T>(&'a mut EdgeConsumer, &'a T);

impl<'a, T> From<(&'a mut EdgeConsumer, &'a T)> for EdgeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut EdgeConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for EdgeConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = EdgeWalk<'a, T>
    where
        Self: 'a;
}

impl<T> TreeWalkServicePort for EdgeWalk<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let var_kind = syntax_types::kind_bits(Kind::Node(Node::VariableName));
        let word_kind = syntax_types::kind_bits(Kind::Node(Node::Word));
        let assign_kind = syntax_types::kind_bits(Kind::Node(Node::VariableAssignment));
        let fn_kind = syntax_types::kind_bits(Kind::Node(Node::FunctionDefinition));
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
                        assert_eq!(self.1.node(decl).kind, assign_kind);
                        assert!(ancs.first().copied() == Some(self.1.root()));
                        self.0.var_decls += 1;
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
                        assert_eq!(self.1.node(outer).kind, assign_kind);
                        assert!(ancs.first().copied() == Some(self.1.root()));
                        self.0.shadows += 1;
                    }
                }
            } else if facts.kind == word_kind {
                let name = self.1.fact(node, SyntaxProperty::StaticName)?;
                let access = self.1.fact(node, SyntaxProperty::BindingAccess)?;
                if name == SyntaxValue::Text("greet".into())
                    && access == SyntaxValue::BindingAccess(BindingAccess::Read)
                    && let NodeLookup::Found(decl) =
                        self.1.semantic_edge(node, SemanticEdge::Declaration)
                {
                    assert_eq!(self.1.node(decl).kind, fn_kind);
                    self.0.func_decls += 1;
                }
            } else {
                // Other AST kinds.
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
    let src = b"#!/usr/bin/env bash\nx=1\ngreet() {\n  local x=2\n  echo \"$x\"\n}\ngreet\n";
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("edges.sh"),
        ByteSlice::from(src.as_slice()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_ne!(consumer.var_decls, 0);
    assert_ne!(consumer.shadows, 0);
    assert_ne!(consumer.func_decls, 0);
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
            NameText::from("t.sh"),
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
            NameText::from("s.sh"),
            ByteSlice::from(b"echo hi".as_slice()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(spaced.0, Flag::Raised);
    Ok("ws_ok")
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("semantic_edges_resolve_declarations_and_shadowing_in_bash"),
        word: Word::Succeeds,
        input: || run_semantic_edges,
        expect: Expect::Value("edges_ok"),
    },
    Case {
        name: CaseName("whitespace_token_presence_tracks_actual_gaps_in_bash"),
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

struct NoopConsumer(usize);
struct NoopWalk<'a, T>(&'a mut NoopConsumer, &'a T);

impl<'a, T> From<(&'a mut NoopConsumer, &'a T)> for NoopWalk<'a, T> {
    fn from((consumer, tree): (&'a mut NoopConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for NoopConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = NoopWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NoopWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let facts = self.1.node(self.1.root());
        assert_eq!(facts.kind.0, 0_u16);
        self.0.0 = self.0.0.saturating_add(1_usize);
        Ok(())
    }
}

#[test]
fn stack_safe_128kib_deep_nesting_250_and_1000() {
    let handle = ThreadBuilder::new()
        .name(String::from("bash-128kib-stack"))
        .stack_size(128_usize * 1024_usize)
        .spawn(|| {
            let adapter = super::factory::new(
                Settings::latest(),
                QuietKit,
                node_factory::new(QuietKit),
                lexical_scope_factory::new,
            );
            let mut storage = adapter.storage();
            let mut consumer = NoopConsumer(0_usize);

            for depth in [250_usize, 1000_usize] {
                let cases = [
                    (
                        "subshells.sh",
                        format!("{}echo ok{}\n", "(".repeat(depth), ")".repeat(depth)),
                    ),
                    (
                        "ifs.sh",
                        format!(
                            "{}echo ok\n{}",
                            "if true; then\n".repeat(depth),
                            "fi\n".repeat(depth)
                        ),
                    ),
                    (
                        "braces.sh",
                        format!("{}echo ok;{}\n", "{ ".repeat(depth), " }".repeat(depth)),
                    ),
                    (
                        "arith.sh",
                        format!("echo {}1{}\n", "$((".repeat(depth), "))".repeat(depth)),
                    ),
                ];
                for (name, src) in cases {
                    let status = open_outbound(
                        &adapter,
                        &mut consumer,
                        &mut storage,
                        NameText::from(name),
                        ByteSlice::from(src.as_bytes()),
                    );
                    assert_eq!(
                        status,
                        Ok(SyntaxAcceptance::Accepted),
                        "failed 128 KiB stack test for {name} at depth {depth}"
                    );
                }
            }
        });
    match handle {
        Ok(join) => assert!(join.join().is_ok(), "128 KiB thread panicked"),
        Err(err) => panic!("failed to spawn 128 KiB stack thread: {err}"),
    }
}

struct HeredocInspectConsumer {
    pipeline_pipes: usize,
    list_or_ors: usize,
    if_fis: usize,
    heredoc_leaked_tokens: usize,
}

struct HeredocInspectWalk<'a, T>(&'a mut HeredocInspectConsumer, &'a T);

impl<'a, T> From<(&'a mut HeredocInspectConsumer, &'a T)> for HeredocInspectWalk<'a, T> {
    fn from((consumer, tree): (&'a mut HeredocInspectConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for HeredocInspectConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = HeredocInspectWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for HeredocInspectWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let pipe_node = syntax_types::kind_bits(Kind::Node(Node::Pipeline));
        let list_node = syntax_types::kind_bits(Kind::Node(Node::List));
        let if_node = syntax_types::kind_bits(Kind::Node(Node::IfStatement));
        let heredoc_node = syntax_types::kind_bits(Kind::Node(Node::HeredocRedirect));
        let pipe_tok = syntax_types::kind_bits(Kind::Token(Token::Pipe));
        let or_tok = syntax_types::kind_bits(Kind::Token(Token::OrOr));
        let fi_tok = syntax_types::kind_bits(Kind::Token(Token::KwFi));
        let shl_tok = syntax_types::kind_bits(Kind::Token(Token::Shl));
        let strip_tok = syntax_types::kind_bits(Kind::Token(Token::HeredocStripOp));
        let ws_tok = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));

        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
        let mut toks = Vec::new();
        while let Some(node) = stack.pop() {
            let kind = self.1.node(node).kind;
            toks.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            if kind == pipe_node {
                for tok in &toks {
                    if tok.kind == pipe_tok {
                        self.0.pipeline_pipes = self.0.pipeline_pipes.saturating_add(1_usize);
                    }
                }
            } else if kind == list_node {
                for tok in &toks {
                    if tok.kind == or_tok {
                        self.0.list_or_ors = self.0.list_or_ors.saturating_add(1_usize);
                    }
                }
            } else if kind == if_node {
                for tok in &toks {
                    if tok.kind == fi_tok {
                        self.0.if_fis = self.0.if_fis.saturating_add(1_usize);
                    }
                }
            } else if kind == heredoc_node {
                for tok in &toks {
                    if tok.kind != shl_tok && tok.kind != strip_tok && tok.kind != ws_tok {
                        self.0.heredoc_leaked_tokens =
                            self.0.heredoc_leaked_tokens.saturating_add(1_usize);
                    }
                }
            } else {
                // Other AST kinds.
            }
            children.clear();
            self.1.children(node, &mut children);
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

struct HeredocCase {
    name: &'static str,
    src: &'static str,
    pipes: usize,
    or_ors: usize,
    fis: usize,
}

const DEFERRED_HEREDOC_CASES: &[HeredocCase] = &[
    HeredocCase {
        name: "t3308_pipeline_redirected_rhs.sh",
        src: "cat <<EOF | sort >expect_notes_x\n$(test_oid hash4a) $commit_sha4\nEOF\n",
        pipes: 1_usize,
        or_ors: 0_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "list_rhs_cmd.sh",
        src: "cat <<EOF >expected || exit 1\ndiff line\nEOF\n",
        pipes: 0_usize,
        or_ors: 1_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "list_rhs_brace.sh",
        src: "fw_setenv -s - <<-EOF || {\n\tubiboot $UBIBOOT\nEOF\n\techo fail\n}\n",
        pipes: 0_usize,
        or_ors: 1_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "multi_pipe.sh",
        src: "cat <<EOF | tr a b | sort\nhello\nEOF\n",
        pipes: 2_usize,
        or_ors: 0_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "two_heredocs_pipe.sh",
        src: "cat <<A | cat <<B\nbodyA\nA\nbodyB\nB\n",
        pipes: 1_usize,
        or_ors: 0_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "if_inline_heredoc.sh",
        src: "if cat <<EOF; then echo ok; fi\nbody\nEOF\n",
        pipes: 0_usize,
        or_ors: 0_usize,
        fis: 1_usize,
    },
    HeredocCase {
        name: "semi_heredoc.sh",
        src: "cat <<EOF; echo after\nbody\nEOF\n",
        pipes: 0_usize,
        or_ors: 0_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "subshell_heredoc.sh",
        src: "(cat <<EOF) || echo fail\nbody\nEOF\n",
        pipes: 0_usize,
        or_ors: 1_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "interleaved_cmd_heredoc.sh",
        src: "cat <<EOF file2 | sort\nbody\nEOF\n",
        pipes: 1_usize,
        or_ors: 0_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "eof_no_newline.sh",
        src: "cat <<EOF | sort",
        pipes: 1_usize,
        or_ors: 0_usize,
        fis: 0_usize,
    },
    HeredocCase {
        name: "tight_heredoc.sh",
        src: "cat<<EOF|sort\nbody\nEOF",
        pipes: 1_usize,
        or_ors: 0_usize,
        fis: 0_usize,
    },
];

#[test]
fn deferred_heredocs_in_pipelines_lists_and_compounds_validate_and_preserve_tokens() {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
        lexical_scope_factory::new,
    );
    let mut storage = adapter.storage();

    for case in DEFERRED_HEREDOC_CASES {
        let mut consumer = HeredocInspectConsumer {
            pipeline_pipes: 0_usize,
            list_or_ors: 0_usize,
            if_fis: 0_usize,
            heredoc_leaked_tokens: 0_usize,
        };
        assert_eq!(
            open_outbound(
                &adapter,
                &mut consumer,
                &mut storage,
                NameText::from(case.name),
                ByteSlice::from(case.src.as_bytes()),
            ),
            Ok(SyntaxAcceptance::Accepted),
            "expected valid Bash for {}: {:?}",
            case.name,
            case.src
        );
        assert_eq!(
            consumer.pipeline_pipes, case.pipes,
            "pipe count for {}",
            case.name
        );
        assert_eq!(
            consumer.list_or_ors, case.or_ors,
            "or_or count for {}",
            case.name
        );
        assert_eq!(consumer.if_fis, case.fis, "fi count for {}", case.name);
        assert_eq!(
            consumer.heredoc_leaked_tokens, 0_usize,
            "HeredocRedirect leaked tokens for {}",
            case.name
        );
    }
}

#[test]
fn validate_flat_tree_still_rejects_overlapping_non_heredoc_siblings() {
    let overlapping = vec![
        FlatBashNode {
            start: 0_u32,
            end: 12_u32,
            subtree_end: 4_u32,
            parent: 0_u32,
            kind: Node::Program,
            field: Field::None,
            edges: SiblingEdges::Neither,
            op: OpToken::Absent,
        },
        FlatBashNode {
            start: 0_u32,
            end: 12_u32,
            subtree_end: 4_u32,
            parent: 0_u32,
            kind: Node::Pipeline,
            field: Field::None,
            edges: SiblingEdges::Neither,
            op: OpToken::Absent,
        },
        FlatBashNode {
            start: 0_u32,
            end: 8_u32,
            subtree_end: 3_u32,
            parent: 1_u32,
            kind: Node::Word,
            field: Field::None,
            edges: SiblingEdges::NoPrev,
            op: OpToken::Absent,
        },
        FlatBashNode {
            start: 5_u32,
            end: 12_u32,
            subtree_end: 4_u32,
            parent: 1_u32,
            kind: Node::Word,
            field: Field::None,
            edges: SiblingEdges::NoNext,
            op: OpToken::Absent,
        },
    ];
    let tokens: &[FlatToken] = &[];
    let comments: &[CommentSpan] = &[];
    assert_eq!(
        schemas::validate_flat_tree(&overlapping, tokens, comments, SourceText("echo | other")),
        Err(WalkError::Library),
        "non-heredoc overlapping siblings must still fail loudly with WalkError::Library"
    );
}

struct CapabilityAuditConsumer {
    supported_ok: usize,
    unsupported_err: usize,
    token_supported_ok: usize,
    token_unsupported_err: usize,
}

struct CapabilityAuditWalk<'a, T>(&'a mut CapabilityAuditConsumer, &'a T);

impl<'a, T> From<(&'a mut CapabilityAuditConsumer, &'a T)> for CapabilityAuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut CapabilityAuditConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for CapabilityAuditConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CapabilityAuditWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CapabilityAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let caps = super::passes::facts::capabilities();
        let root = self.1.root();
        let mut leaf_pair = None;
        let mut stack = vec![root];
        let mut children = Vec::new();
        let mut toks = Vec::new();
        while let Some(node) = stack.pop() {
            toks.clear();
            self.1
                .tokens(node, TokenSelection::SignificantOnly, &mut toks);
            if let Some(&tok) = toks.first()
                && self.1.node(node).span == tok.span
            {
                leaf_pair = Some((node, tok));
                break;
            }
            children.clear();
            self.1.children(node, &mut children);
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
        let Some((owner, tok)) = leaf_pair else {
            return Err(WalkError::Library);
        };
        for prop in SyntaxProperty::iter() {
            let is_supported = caps.supported_properties.with(prop) == caps.supported_properties;
            let is_token_supported = caps.token_properties.with(prop) == caps.token_properties;
            if is_token_supported {
                assert!(
                    is_supported,
                    "token_properties must be a subset of supported_properties for {prop:?}"
                );
            }
            match self.1.fact(owner, prop) {
                Ok(_) => {
                    assert!(
                        is_supported,
                        "unsupported property {prop:?} unexpectedly returned Ok from fact()"
                    );
                    self.0.supported_ok = self.0.supported_ok.saturating_add(1_usize);
                }
                Err(WalkError::Unsupported) => {
                    assert!(
                        !is_supported,
                        "supported property {prop:?} returned WalkError::Unsupported from fact()"
                    );
                    self.0.unsupported_err = self.0.unsupported_err.saturating_add(1_usize);
                }
                Err(other) => return Err(other),
            }
            match self.1.token_fact(owner, tok, prop) {
                Ok(_) => {
                    assert!(
                        is_token_supported,
                        "unsupported token property {prop:?} unexpectedly returned Ok from token_fact()"
                    );
                    self.0.token_supported_ok = self.0.token_supported_ok.saturating_add(1_usize);
                }
                Err(WalkError::Unsupported) => {
                    assert!(
                        !is_token_supported,
                        "supported token property {prop:?} returned WalkError::Unsupported from token_fact()"
                    );
                    self.0.token_unsupported_err =
                        self.0.token_unsupported_err.saturating_add(1_usize);
                }
                Err(other) => return Err(other),
            }
        }
        let _: KindBits = self.1.node(root).kind;
        Ok(())
    }
}

#[test]
fn f10_capabilities_exhaustive_self_consistency_across_all_syntax_properties() {
    let adapter = super::factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
        lexical_scope_factory::new,
    );
    let mut storage = adapter.storage();
    let mut consumer = CapabilityAuditConsumer {
        supported_ok: 0_usize,
        unsupported_err: 0_usize,
        token_supported_ok: 0_usize,
        token_unsupported_err: 0_usize,
    };
    assert_eq!(
        open_outbound(
            &adapter,
            &mut consumer,
            &mut storage,
            NameText::from("caps.sh"),
            ByteSlice::from(b"x=42\necho \"$x\"\n".as_slice()),
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(consumer.supported_ok + consumer.unsupported_err, 41_usize);
    assert_eq!(
        consumer.token_supported_ok + consumer.token_unsupported_err,
        41_usize
    );
    assert_eq!(consumer.supported_ok, 21_usize);
    assert_eq!(consumer.token_supported_ok, 9_usize);
}
