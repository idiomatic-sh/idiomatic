//! Dedicated regression tests closing Codex findings NP-02, NP-07..NP-12, NP-24, and NP-25.

use super::super::constants::NONE_NODE;
use super::super::factory;
use super::super::types::{
    BashBytePos, CommentSpan, DraftNode, FlatBashNode, FlatToken, NodeIdx, OpToken, ParseFailure,
    SourceText,
};
use super::flatten;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::factory as node_factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{Settings, Version};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, NodeList, SiblingEdges, SyntaxToken, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::lexical_scope::interface_test::{
    NoopLexicalScopeService, ScopedTestConsumer,
};
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_operators::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty,
};

#[derive(Clone, Debug)]
struct NodeSnap {
    kind: KindBits,
    field: FieldCode,
    span: ByteSpan,
    children: Vec<Self>,
    tokens: Vec<SyntaxToken>,
    static_name: SyntaxValue,
    string_decoded: SyntaxValue,
    binding_access: SyntaxValue,
}

struct SnapConsumer {
    root: Option<NodeSnap>,
    has_ws: Flag,
}

struct SnapWalk<'a, T>(&'a mut SnapConsumer, &'a T);

impl<'a, T> From<(&'a mut SnapConsumer, &'a T)> for SnapWalk<'a, T> {
    fn from((consumer, tree): (&'a mut SnapConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for SnapConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = SnapWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

fn build_snap<T>(tree: &T, node: T::Node) -> Result<NodeSnap, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let facts = tree.node(node);
    let mut raw_children = NodeList(Vec::new());
    tree.children(node, &mut raw_children);
    let mut children = Vec::with_capacity(raw_children.0.len());
    for child in raw_children.0 {
        children.push(build_snap(tree, child)?);
    }
    let mut tokens = SyntaxTokenList(Vec::new());
    tree.tokens(node, TokenSelection::All, &mut tokens);
    let static_name = tree.fact(node, SyntaxProperty::StaticName)?;
    let string_decoded = tree.fact(node, SyntaxProperty::StringDecoded)?;
    let binding_access = tree.fact(node, SyntaxProperty::BindingAccess)?;
    Ok(NodeSnap {
        kind: facts.kind,
        field: facts.field,
        span: facts.span,
        children,
        tokens: tokens.0,
        static_name,
        string_decoded,
        binding_access,
    })
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for SnapWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let snap = build_snap(self.1, root)?;
        let ws = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        self.0.has_ws = self.1.has_token_kind(ws);
        self.0.root = Some(snap);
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
    let mut scoped = ScopedTestConsumer::from((consumer, lexical_scope_factory::new(QuietKit)));
    let mut session = P::Session::from((
        adapter,
        TreeSessionContext {
            consumer: &mut scoped,
            storage,
        },
    ));
    session.open_tree(file, source)
}

fn parse_with_version(
    version: Version,
    src: &str,
) -> Result<(SyntaxAcceptance, SnapConsumer), WalkError> {
    let adapter = factory::new(
        Settings::new(version),
        QuietKit,
        node_factory::new(QuietKit),
    );
    let mut storage = adapter.storage();
    let mut consumer = SnapConsumer {
        root: None,
        has_ws: Flag::Lowered,
    };
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("audit.sh"),
        ByteSlice::from(src.as_bytes()),
    )?;
    Ok((status, consumer))
}

fn parse_latest(src: &str) -> NodeSnap {
    let (status, consumer) = parse_with_version(Version::Bash5, src)
        .unwrap_or_else(|err| panic!("unexpected library error parsing {src:?}: {err:?}"));
    assert_eq!(
        status,
        SyntaxAcceptance::Accepted,
        "expected valid Bash for {src:?}"
    );
    consumer
        .root
        .unwrap_or_else(|| panic!("missing root snapshot for {src:?}"))
}

fn kind(node: Node) -> KindBits {
    syntax_types::kind_bits(Kind::Node(node))
}

fn tok_kind(tok: Token) -> KindBits {
    syntax_types::kind_bits(Kind::Token(tok))
}

fn find_all<'a>(node: &'a NodeSnap, target: Node, out: &mut Vec<&'a NodeSnap>) {
    if node.kind == kind(target) {
        out.push(node);
    }
    for child in &node.children {
        find_all(child, target, out);
    }
}

fn run_np02() -> Result<&'static str, WalkError> {
    let bad_draft = vec![DraftNode {
        start: BashBytePos(0_u32),
        end: BashBytePos(4_u32),
        first_child: NodeIdx(99_u32),
        last_child: NodeIdx(99_u32),
        next_sibling: NONE_NODE,
        kind: Node::Program,
        field: Field::None,
        op: OpToken::Absent,
    }];
    let mut out = Vec::new();
    let res = flatten::flatten_draft(
        &bad_draft,
        NodeIdx(0_u32),
        &mut out,
        &[],
        BashBytePos(4_u32),
        EMPTY_KIND_MASK,
    );
    assert_eq!(res, Err(ParseFailure::Library));

    let bad_root = flatten::flatten_draft(
        &bad_draft,
        NodeIdx(77_u32),
        &mut out,
        &[],
        BashBytePos(4_u32),
        EMPTY_KIND_MASK,
    );
    assert_eq!(bad_root, Err(ParseFailure::Library));

    let out_of_order_nodes = vec![
        FlatBashNode {
            start: BashBytePos(0_u32),
            end: BashBytePos(12_u32),
            subtree_end: NodeIdx(3_u32),
            parent: NodeIdx(0_u32),
            kind: Node::Program,
            field: Field::None,
            edges: SiblingEdges::Neither,
            op: OpToken::Absent,
        },
        FlatBashNode {
            start: BashBytePos(5_u32),
            end: BashBytePos(12_u32),
            subtree_end: NodeIdx(2_u32),
            parent: NodeIdx(0_u32),
            kind: Node::Word,
            field: Field::None,
            edges: SiblingEdges::NoPrev,
            op: OpToken::Absent,
        },
        FlatBashNode {
            start: BashBytePos(0_u32),
            end: BashBytePos(4_u32),
            subtree_end: NodeIdx(3_u32),
            parent: NodeIdx(0_u32),
            kind: Node::Word,
            field: Field::None,
            edges: SiblingEdges::NoNext,
            op: OpToken::Absent,
        },
    ];
    let tokens: &[FlatToken] = &[];
    let comments: &[CommentSpan] = &[];
    assert_eq!(
        flatten::validate_flat_tree(
            &out_of_order_nodes,
            tokens,
            comments,
            SourceText(">out echo hi")
        ),
        Err(WalkError::Library)
    );
    Ok("np02_ok")
}

fn run_np07() -> Result<&'static str, WalkError> {
    let unquoted_src =
        "USER=ada\ncat <<EOF\nHello $USER $(echo hi) $((1 + 2)) ${USER:-x} \\$lit\nEOF\n";
    let unquoted = parse_latest(unquoted_src);
    let mut bodies = Vec::new();
    find_all(&unquoted, Node::HeredocBody, &mut bodies);
    assert_eq!(bodies.len(), 1_usize);
    let body = bodies[0];

    let mut simple_exps = Vec::new();
    find_all(body, Node::SimpleExpansion, &mut simple_exps);
    assert_eq!(simple_exps.len(), 1_usize);
    let user_start = usize::try_from(simple_exps[0].span.start.0).unwrap_or(0_usize);
    let user_end = usize::try_from(simple_exps[0].span.end.0).unwrap_or(0_usize);
    assert_eq!(unquoted_src.get(user_start..user_end), Some("$USER"));
    assert_eq!(
        simple_exps[0].children[0].binding_access,
        SyntaxValue::BindingAccess(BindingAccess::Read)
    );

    let mut cmd_subs = Vec::new();
    find_all(body, Node::CommandSubstitution, &mut cmd_subs);
    assert_eq!(cmd_subs.len(), 1_usize);

    let mut arith_exps = Vec::new();
    find_all(body, Node::ArithmeticExpansion, &mut arith_exps);
    assert_eq!(arith_exps.len(), 1_usize);

    let mut param_exps = Vec::new();
    find_all(body, Node::Expansion, &mut param_exps);
    assert_eq!(param_exps.len(), 1_usize);

    let quoted_src = "cat <<'EOF'\nHello $USER $(echo hi) $((1 + 2))\nEOF\n";
    let quoted = parse_latest(quoted_src);
    let mut quoted_bodies = Vec::new();
    find_all(&quoted, Node::HeredocBody, &mut quoted_bodies);
    assert_eq!(quoted_bodies.len(), 1_usize);
    assert_eq!(quoted_bodies[0].children.len(), 1_usize);
    assert_eq!(
        quoted_bodies[0].children[0].kind,
        kind(Node::HeredocContent)
    );

    let chained = parse_latest("cat <<EOF &&\n$USER\nEOF\n\necho done\n");
    let mut chained_exps = Vec::new();
    find_all(&chained, Node::SimpleExpansion, &mut chained_exps);
    assert_eq!(chained_exps.len(), 1_usize);

    let src = "cat <<OUT <<'LITERAL' <<NEXT\n$(cat <<INNER\n$inside\nINNER\n)\nOUT\n$literal\nLITERAL\n$next\nNEXT\ncat <<LAST\n$last\nLAST\n";
    let root = parse_latest(src);
    let mut queued_bodies = Vec::new();
    find_all(&root, Node::HeredocBody, &mut queued_bodies);
    let parts = |nodes: &[&NodeSnap]| {
        nodes
            .iter()
            .map(|n| {
                let start = usize::try_from(n.span.start.0).expect("start");
                let end = usize::try_from(n.span.end.0).expect("end");
                src.get(start..end).expect("body")
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        parts(&queued_bodies),
        [
            "$(cat <<INNER\n$inside\nINNER\n)\n",
            "$inside\n",
            "$literal\n",
            "$next\n",
            "$last\n"
        ]
    );
    let mut refs = Vec::new();
    find_all(&root, Node::SimpleExpansion, &mut refs);
    assert_eq!(parts(&refs), ["$inside", "$next", "$last"]);
    Ok("np07_ok")
}

fn run_np08() -> Result<&'static str, WalkError> {
    let root = parse_latest("! false | true\n");
    assert_eq!(root.children.len(), 1_usize);
    let neg = &root.children[0];
    assert_eq!(neg.kind, kind(Node::NegatedCommand));
    assert_eq!(neg.span.start.0, 0_u32);
    assert_eq!(neg.span.end.0, 14_u32);
    assert_eq!(neg.children.len(), 1_usize);
    let pipe = &neg.children[0];
    assert_eq!(pipe.kind, kind(Node::Pipeline));
    assert_eq!(pipe.children.len(), 2_usize);
    assert_eq!(
        pipe.children[0].static_name,
        SyntaxValue::Text("false".into())
    );
    assert_eq!(
        pipe.children[1].static_name,
        SyntaxValue::Text("true".into())
    );

    let dbl = parse_latest("! ! false | true\n");
    assert_eq!(dbl.children[0].kind, kind(Node::NegatedCommand));
    assert_eq!(dbl.children[0].children[0].kind, kind(Node::NegatedCommand));
    assert_eq!(
        dbl.children[0].children[0].children[0].kind,
        kind(Node::Pipeline)
    );

    let (mid_bang, _) = parse_with_version(Version::Bash5, "false | ! true\n")?;
    assert_eq!(mid_bang, SyntaxAcceptance::Rejected);
    Ok("np08_ok")
}

fn run_np09() -> Result<&'static str, WalkError> {
    let arith = parse_latest("arr[i + 1]=value\n");
    let mut subs = Vec::new();
    find_all(&arith, Node::Subscript, &mut subs);
    assert_eq!(subs.len(), 1_usize);
    assert_eq!(subs[0].children.len(), 2_usize);
    assert_eq!(subs[0].children[0].kind, kind(Node::VariableName));
    assert_eq!(subs[0].children[1].kind, kind(Node::BinaryExpression));
    assert_eq!(subs[0].children[1].field, FieldCode::from(Field::Index));

    let var_idx = parse_latest("arr[$index]=value\n");
    let mut var_subs = Vec::new();
    find_all(&var_idx, Node::Subscript, &mut var_subs);
    assert_eq!(var_subs.len(), 1_usize);
    assert_eq!(var_subs[0].children[1].kind, kind(Node::SimpleExpansion));

    let quoted_key =
        parse_latest("declare -A map\nmap[\"]\"]=ok\nmap[']']=ok\necho \"${map[\"]\"]}\"\n");
    let mut q_subs = Vec::new();
    find_all(&quoted_key, Node::Subscript, &mut q_subs);
    assert_eq!(q_subs.len(), 3_usize);
    assert_eq!(q_subs[0].children[1].kind, kind(Node::String));
    assert_eq!(
        q_subs[0].children[1].string_decoded,
        SyntaxValue::Text("]".into())
    );
    assert_eq!(q_subs[1].children[1].kind, kind(Node::RawString));
    assert_eq!(
        q_subs[1].children[1].string_decoded,
        SyntaxValue::Text("]".into())
    );
    assert_eq!(q_subs[2].children[1].kind, kind(Node::String));

    let word_keys = parse_latest("map[foo.bar]=1\nmap[a$b]=2\ndeclare -A m=([\"]\"]=ok)\n");
    let mut w_subs = Vec::new();
    find_all(&word_keys, Node::Subscript, &mut w_subs);
    assert_eq!(w_subs.len(), 2_usize);
    assert_eq!(w_subs[0].children[1].kind, kind(Node::Word));
    assert_eq!(w_subs[1].children[1].kind, kind(Node::Concatenation));
    Ok("np09_ok")
}

fn run_np10() -> Result<&'static str, WalkError> {
    let arith = parse_latest("(( x = 1 +\n   2 ))\n");
    assert_eq!(arith.children.len(), 1_usize);
    let stmt = &arith.children[0];
    assert_eq!(stmt.kind, kind(Node::CompoundStatement));
    assert_eq!(stmt.children.len(), 1_usize);
    assert_eq!(stmt.children[0].kind, kind(Node::BinaryExpression));

    let multiline_leading = parse_latest("((\n  y = 3\n  + 4\n))\n");
    assert_eq!(
        multiline_leading.children[0].kind,
        kind(Node::CompoundStatement)
    );

    let subshell = parse_latest("((\n  echo a\n  echo b\n))\n");
    assert_eq!(subshell.children[0].kind, kind(Node::Subshell));
    assert_eq!(subshell.children[0].children[0].kind, kind(Node::Subshell));
    Ok("np10_ok")
}

fn run_np11() -> Result<&'static str, WalkError> {
    let empty_str = parse_latest("echo \"\"\n");
    let mut strings = Vec::new();
    find_all(&empty_str, Node::String, &mut strings);
    assert_eq!(strings.len(), 1_usize);
    assert!(strings[0].children.is_empty());
    assert_eq!(strings[0].tokens.len(), 2_usize);
    assert_eq!(strings[0].tokens[0].kind, tok_kind(Token::DoubleQuote));
    assert_eq!(strings[0].tokens[1].kind, tok_kind(Token::DoubleQuote));

    let (status, comment_only) = parse_with_version(Version::Bash5, "# only comment\n")?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    let root = comment_only
        .root
        .unwrap_or_else(|| panic!("missing root snapshot"));
    assert!(root.children.is_empty());
    assert!(
        root.tokens
            .iter()
            .any(|tok| tok.kind == tok_kind(Token::Comment))
    );
    assert_eq!(comment_only.has_ws, Flag::Raised);

    let empty_arr = parse_latest("a=()\n");
    let mut arrs = Vec::new();
    find_all(&empty_arr, Node::Array, &mut arrs);
    assert_eq!(arrs.len(), 1_usize);
    assert!(arrs[0].children.is_empty());
    assert_eq!(arrs[0].tokens.len(), 2_usize);
    assert_eq!(arrs[0].tokens[0].kind, tok_kind(Token::LParen));
    assert_eq!(arrs[0].tokens[1].kind, tok_kind(Token::RParen));
    Ok("np11_ok")
}

fn run_np12_leading_and_interleaved() -> Result<&'static str, WalkError> {
    let leading = parse_latest(">out echo hello\n");
    let rstmt = &leading.children[0];
    assert_eq!(rstmt.kind, kind(Node::RedirectedStatement));
    assert_eq!(rstmt.children.len(), 2_usize);
    assert_eq!(rstmt.children[0].kind, kind(Node::FileRedirect));
    assert_eq!(rstmt.children[0].field, FieldCode::from(Field::Redirect));
    assert_eq!(rstmt.children[0].span.start.0, 0_u32);
    assert_eq!(rstmt.children[0].span.end.0, 4_u32);
    assert_eq!(rstmt.children[1].kind, kind(Node::Command));
    assert_eq!(rstmt.children[1].field, FieldCode::from(Field::Body));
    assert_eq!(rstmt.children[1].span.start.0, 5_u32);
    assert_eq!(rstmt.children[1].span.end.0, 15_u32);

    let interleaved = parse_latest("echo >out hello\n");
    let cmd = &interleaved.children[0];
    assert_eq!(cmd.kind, kind(Node::Command));
    assert_eq!(cmd.children.len(), 3_usize);
    assert_eq!(cmd.children[0].kind, kind(Node::CommandName));
    assert_eq!(cmd.children[1].kind, kind(Node::FileRedirect));
    assert_eq!(cmd.children[1].field, FieldCode::from(Field::Redirect));
    assert_eq!(cmd.children[2].kind, kind(Node::Word));
    assert_eq!(cmd.children[2].field, FieldCode::from(Field::Argument));
    assert!(cmd.children[0].span.end.0 <= cmd.children[1].span.start.0);
    assert!(cmd.children[1].span.end.0 <= cmd.children[2].span.start.0);
    Ok("np12a_ok")
}

fn run_np12_mixed_and_assignments() -> Result<&'static str, WalkError> {
    let mixed = parse_latest("<in echo >mid hello >out\n");
    let mr = &mixed.children[0];
    assert_eq!(mr.kind, kind(Node::RedirectedStatement));
    assert_eq!(mr.children.len(), 3_usize);
    assert_eq!(mr.children[0].kind, kind(Node::FileRedirect));
    assert_eq!(mr.children[1].kind, kind(Node::Command));
    assert_eq!(mr.children[2].kind, kind(Node::FileRedirect));
    assert_eq!(mr.children[1].children.len(), 3_usize);

    let lead_assign = parse_latest(">out a=1\n");
    let la = &lead_assign.children[0];
    assert_eq!(la.kind, kind(Node::RedirectedStatement));
    assert_eq!(la.children[0].kind, kind(Node::FileRedirect));
    assert_eq!(la.children[1].kind, kind(Node::VariableAssignment));
    Ok("np12b_ok")
}

fn run_np24() -> Result<&'static str, WalkError> {
    let keep_bs = parse_latest("cat <<\"A\\B\"\ncontent\nA\\B\n");
    let mut ends = Vec::new();
    find_all(&keep_bs, Node::HeredocEnd, &mut ends);
    assert_eq!(ends.len(), 1_usize);
    assert_eq!(ends[0].static_name, SyntaxValue::Text("A\\B".into()));

    let esc_dollar = parse_latest("cat <<\"A\\$B\"\ncontent\nA$B\n");
    let mut d_ends = Vec::new();
    find_all(&esc_dollar, Node::HeredocEnd, &mut d_ends);
    assert_eq!(d_ends.len(), 1_usize);
    assert_eq!(d_ends[0].static_name, SyntaxValue::Text("A$B".into()));

    let esc_bs = parse_latest("cat <<\"A\\\\B\"\ncontent\nA\\B\n");
    let mut b_ends = Vec::new();
    find_all(&esc_bs, Node::HeredocEnd, &mut b_ends);
    assert_eq!(b_ends.len(), 1_usize);
    assert_eq!(b_ends[0].static_name, SyntaxValue::Text("A\\B".into()));
    Ok("np24_ok")
}

fn run_np25() -> Result<&'static str, WalkError> {
    let root = parse_latest(
        "echo $'\\x41' $'\\101' $'\\u03b1' $'\\U0001F600' $'\\xc3\\xa9' $'\\cA' $'\\c?' $'\\xZZ' $'\\xff' $'\\ud800'\n",
    );
    let mut ansi = Vec::new();
    find_all(&root, Node::AnsiCString, &mut ansi);
    assert_eq!(ansi.len(), 10_usize);
    assert_eq!(ansi[0].string_decoded, SyntaxValue::Text("A".into()));
    assert_eq!(ansi[1].string_decoded, SyntaxValue::Text("A".into()));
    assert_eq!(ansi[2].string_decoded, SyntaxValue::Text("α".into()));
    assert_eq!(ansi[3].string_decoded, SyntaxValue::Text("😀".into()));
    assert_eq!(ansi[4].string_decoded, SyntaxValue::Text("é".into()));
    assert_eq!(ansi[5].string_decoded, SyntaxValue::Text("\u{0001}".into()));
    assert_eq!(ansi[6].string_decoded, SyntaxValue::Text("\u{007F}".into()));
    assert_eq!(ansi[7].string_decoded, SyntaxValue::Text("\\xZZ".into()));
    assert_eq!(ansi[8].string_decoded, SyntaxValue::Absent);
    assert_eq!(ansi[9].string_decoded, SyntaxValue::Absent);
    Ok("np25_ok")
}

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("np02_invalid_draft_and_out_of_order_flat_tree_fail_loudly"),
        word: Word::Succeeds,
        input: || run_np02,
        expect: Expect::Value("np02_ok"),
    },
    Case {
        name: CaseName("np07_unquoted_heredoc_parses_expansions_and_quoted_stays_literal"),
        word: Word::Succeeds,
        input: || run_np07,
        expect: Expect::Value("np07_ok"),
    },
    Case {
        name: CaseName("np08_pipeline_negation_wraps_entire_pipeline"),
        word: Word::Succeeds,
        input: || run_np08,
        expect: Expect::Value("np08_ok"),
    },
    Case {
        name: CaseName("np09_assignment_subscripts_parse_expressions_and_quoted_brackets"),
        word: Word::Succeeds,
        input: || run_np09,
        expect: Expect::Value("np09_ok"),
    },
    Case {
        name: CaseName("np10_multiline_arithmetic_command_vs_nested_subshell"),
        word: Word::Succeeds,
        input: || run_np10,
        expect: Expect::Value("np10_ok"),
    },
    Case {
        name: CaseName("np11_childless_compound_nodes_project_direct_tokens"),
        word: Word::Succeeds,
        input: || run_np11,
        expect: Expect::Value("np11_ok"),
    },
    Case {
        name: CaseName("np12_redirects_preserve_source_order_leading_and_interleaved"),
        word: Word::Succeeds,
        input: || run_np12_leading_and_interleaved,
        expect: Expect::Value("np12a_ok"),
    },
    Case {
        name: CaseName("np12_redirects_preserve_source_order_mixed_and_assignments"),
        word: Word::Succeeds,
        input: || run_np12_mixed_and_assignments,
        expect: Expect::Value("np12b_ok"),
    },
    Case {
        name: CaseName("np24_double_quoted_heredoc_delimiter_follows_bash_escape_rules"),
        word: Word::Succeeds,
        input: || run_np24,
        expect: Expect::Value("np24_ok"),
    },
    Case {
        name: CaseName("np25_ansi_c_decoding_handles_hex_octal_unicode_control_non_utf8"),
        word: Word::Succeeds,
        input: || run_np25,
        expect: Expect::Value("np25_ok"),
    },
];

fn subject(run: Input) -> Result<Value, Failure> {
    run()
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
