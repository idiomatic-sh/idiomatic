//! Dedicated regression tests closing Codex findings NP-02, NP-07..NP-12, NP-24..NP-27, and F-10.

use super::constants::NONE_NODE;
use super::factory;
use super::passes::flatten;
use super::schemas;
use super::types::{
    CommentSpan, DraftNode, FlatBashNode, FlatToken, OpToken, ParseFailure, SourceText,
};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::factory as node_factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{BashVersion, Settings};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SiblingEdges, SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty,
};

/// Snapshot of one AST node captured during a test walk.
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

/// Consumer capturing the full AST tree snapshot and file token presence mask.
struct SnapConsumer {
    root: Option<NodeSnap>,
    has_ws: Flag,
    token_fact_checks: Vec<(SyntaxProperty, Result<SyntaxValue, WalkError>)>,
    const_key_err: Option<WalkError>,
}

struct SnapWalk<'a, T>(&'a mut SnapConsumer, &'a T);

impl<'a, T> From<(&'a mut SnapConsumer, &'a T)> for SnapWalk<'a, T> {
    fn from((consumer, tree): (&'a mut SnapConsumer, &'a T)) -> Self {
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

impl TreeConsumerServicePort for SnapConsumer {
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
    let mut raw_children = Vec::new();
    tree.children(node, &mut raw_children);
    let mut children = Vec::with_capacity(raw_children.len());
    for child in raw_children {
        children.push(build_snap(tree, child)?);
    }
    let mut tokens = Vec::new();
    tree.tokens(node, TokenSelection::All, &mut tokens);
    let static_name = tree.fact(node, SyntaxProperty::StaticName)?;
    let string_decoded = tree.fact(node, SyntaxProperty::StringDecoded)?;
    let binding_access = tree.fact(node, SyntaxProperty::BindingAccess)?;
    Ok(NodeSnap {
        kind: facts.kind,
        field: facts.field,
        span: facts.span,
        children,
        tokens,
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
        self.0.const_key_err = self.1.fact(root, SyntaxProperty::ConstantKey).err();
        let mut first_leaf_tok = None;
        let mut stack = vec![root];
        let mut children = Vec::new();
        while let Some(cur) = stack.pop() {
            let mut toks = Vec::new();
            self.1
                .tokens(cur, TokenSelection::SignificantOnly, &mut toks);
            if let Some(&tok) = toks.first()
                && self.1.node(cur).span == tok.span
            {
                first_leaf_tok = Some((cur, tok));
                break;
            }
            children.clear();
            self.1.children(cur, &mut children);
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
        if let Some((owner, tok)) = first_leaf_tok {
            for prop in [
                SyntaxProperty::StaticName,
                SyntaxProperty::ConstantKey,
                SyntaxProperty::BindingReads,
                SyntaxProperty::ExpressionKey,
                SyntaxProperty::ScopeId,
            ] {
                let res = self.1.token_fact(owner, tok, prop);
                self.0.token_fact_checks.push((prop, res));
            }
        }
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
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(file, source)
}

fn parse_with_version(
    version: BashVersion,
    src: &str,
) -> Result<(SyntaxAcceptance, SnapConsumer), WalkError> {
    let adapter = factory::new(
        Settings::new(version),
        QuietKit,
        node_factory::new(QuietKit),
        lexical_scope_factory::new,
    );
    let mut storage = adapter.storage();
    let mut consumer = SnapConsumer {
        root: None,
        has_ws: Flag::Lowered,
        token_fact_checks: Vec::new(),
        const_key_err: None,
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
    let (status, consumer) = parse_with_version(BashVersion::Bash5, src)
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

#[test]
fn np02_invalid_draft_and_out_of_order_flat_tree_fail_loudly() {
    let bad_draft = vec![DraftNode {
        start: 0_u32,
        end: 4_u32,
        first_child: 99_u32,
        last_child: 99_u32,
        next_sibling: NONE_NODE,
        kind: Node::Program,
        field: Field::None,
        op: OpToken::Absent,
    }];
    let mut out = Vec::new();
    let res = flatten::flatten_draft(&bad_draft, 0_u32, &mut out, &[], 4_u32, KindMask::EMPTY);
    assert_eq!(
        res,
        Err(ParseFailure::Library),
        "dangling draft child index must return ParseFailure::Library"
    );

    let bad_root =
        flatten::flatten_draft(&bad_draft, 77_u32, &mut out, &[], 4_u32, KindMask::EMPTY);
    assert_eq!(
        bad_root,
        Err(ParseFailure::Library),
        "missing draft root must return ParseFailure::Library"
    );

    let out_of_order_nodes = vec![
        FlatBashNode {
            start: 0_u32,
            end: 12_u32,
            subtree_end: 3_u32,
            parent: 0_u32,
            kind: Node::Program,
            field: Field::None,
            edges: SiblingEdges::Neither,
            op: OpToken::Absent,
        },
        FlatBashNode {
            start: 5_u32,
            end: 12_u32,
            subtree_end: 2_u32,
            parent: 0_u32,
            kind: Node::Word,
            field: Field::None,
            edges: SiblingEdges::NoPrev,
            op: OpToken::Absent,
        },
        FlatBashNode {
            start: 0_u32,
            end: 4_u32,
            subtree_end: 3_u32,
            parent: 0_u32,
            kind: Node::Word,
            field: Field::None,
            edges: SiblingEdges::NoNext,
            op: OpToken::Absent,
        },
    ];
    let tokens: &[FlatToken] = &[];
    let comments: &[CommentSpan] = &[];
    assert_eq!(
        schemas::validate_flat_tree(
            &out_of_order_nodes,
            tokens,
            comments,
            SourceText(">out echo hi")
        ),
        Err(WalkError::Library),
        "reversed sibling byte spans must be rejected by validate_flat_tree"
    );
}

#[test]
fn np07_unquoted_heredoc_parses_expansions_and_quoted_heredoc_stays_literal() {
    let unquoted_src =
        "USER=ada\ncat <<EOF\nHello $USER $(echo hi) $((1 + 2)) ${USER:-x} \\$lit\nEOF\n";
    let unquoted = parse_latest(unquoted_src);
    let mut bodies = Vec::new();
    find_all(&unquoted, Node::HeredocBody, &mut bodies);
    assert_eq!(bodies.len(), 1_usize);
    let body = bodies[0];

    let mut simple_exps = Vec::new();
    find_all(body, Node::SimpleExpansion, &mut simple_exps);
    assert_eq!(
        simple_exps.len(),
        1_usize,
        "unquoted heredoc must parse $USER as SimpleExpansion while keeping \\$lit literal"
    );
    let user_start = usize::try_from(simple_exps[0].span.start.0).unwrap_or(0_usize);
    let user_end = usize::try_from(simple_exps[0].span.end.0).unwrap_or(0_usize);
    assert_eq!(unquoted_src.get(user_start..user_end), Some("$USER"));
    assert_eq!(
        simple_exps[0].children[0].binding_access,
        SyntaxValue::BindingAccess(BindingAccess::Read),
        "$USER inside unquoted heredoc must resolve as a variable read"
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
}

#[test]
fn np08_pipeline_negation_wraps_entire_pipeline() {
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

    let (mid_bang, _) = parse_with_version(BashVersion::Bash5, "false | ! true\n")
        .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
    assert_eq!(
        mid_bang,
        SyntaxAcceptance::Rejected,
        "mid-pipeline `!` must be rejected"
    );
}

#[test]
fn np09_assignment_subscripts_parse_expressions_and_quoted_brackets() {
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
}

#[test]
fn np10_multiline_arithmetic_command_vs_nested_subshell() {
    let arith = parse_latest("(( x = 1 +\n   2 ))\n");
    assert_eq!(arith.children.len(), 1_usize);
    let stmt = &arith.children[0];
    assert_eq!(
        stmt.kind,
        kind(Node::CompoundStatement),
        "multiline arithmetic command must not be misclassified as Subshell"
    );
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
}

#[test]
fn np11_childless_compound_nodes_project_direct_tokens() {
    let empty_str = parse_latest("echo \"\"\n");
    let mut strings = Vec::new();
    find_all(&empty_str, Node::String, &mut strings);
    assert_eq!(strings.len(), 1_usize);
    assert!(strings[0].children.is_empty());
    assert_eq!(
        strings[0].tokens.len(),
        2_usize,
        "empty double-quoted string must project opening and closing DoubleQuote tokens"
    );
    assert_eq!(strings[0].tokens[0].kind, tok_kind(Token::DoubleQuote));
    assert_eq!(strings[0].tokens[1].kind, tok_kind(Token::DoubleQuote));

    let (status, comment_only) = parse_with_version(BashVersion::Bash5, "# only comment\n")
        .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
    assert_eq!(status, SyntaxAcceptance::Accepted);
    let root = comment_only
        .root
        .unwrap_or_else(|| panic!("missing root snapshot"));
    assert!(root.children.is_empty());
    assert!(
        root.tokens
            .iter()
            .any(|tok| tok.kind == tok_kind(Token::Comment)),
        "comment-only program root must project its Comment token"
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
}

#[test]
fn np12_redirects_preserve_source_order_for_leading_and_interleaved() {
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
}

#[test]
fn np12_redirects_preserve_source_order_for_mixed_and_assignments() {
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
}

#[test]
fn np24_double_quoted_heredoc_delimiter_follows_bash_escape_rules() {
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
}

#[test]
fn np25_ansi_c_decoding_handles_hex_octal_unicode_control_and_non_utf8() {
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
}

#[test]
fn np26_and_np27_provider_identity_and_bash_version_enforcement() {
    for (ver, expected_id) in [
        (BashVersion::Bash3, "bash:flat_tree:version=Bash3"),
        (BashVersion::Bash4, "bash:flat_tree:version=Bash4"),
        (BashVersion::Bash5, "bash:flat_tree:version=Bash5"),
    ] {
        let adapter = factory::new(
            Settings::new(ver),
            QuietKit,
            node_factory::new(QuietKit),
            lexical_scope_factory::new,
        );
        let id = adapter.provider_identity();
        assert_eq!(id, expected_id);
        assert!(!id.contains("ts_tree"));
    }

    let bash4_features = [
        "echo a |& cat\n",
        "echo a &>>out\n",
        "case x in a) echo 1 ;& b) echo 2 ;;& esac\n",
        "echo \"${x^^}\"\n",
        "echo \"${x@Q}\"\n",
    ];
    for src in bash4_features {
        let (v3, _) = parse_with_version(BashVersion::Bash3, src)
            .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
        let (v4, _) = parse_with_version(BashVersion::Bash4, src)
            .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
        let (v5, _) = parse_with_version(BashVersion::Bash5, src)
            .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
        assert_eq!(v3, SyntaxAcceptance::Rejected, "Bash3 must reject {src:?}");
        assert_eq!(v4, SyntaxAcceptance::Accepted, "Bash4 must accept {src:?}");
        assert_eq!(v5, SyntaxAcceptance::Accepted, "Bash5 must accept {src:?}");
    }

    let bash5_features = [
        "echo \"${x@U}\"\n",
        "echo \"${x@L}\"\n",
        "echo \"${x@K}\"\n",
    ];
    for src in bash5_features {
        let (v3, _) = parse_with_version(BashVersion::Bash3, src)
            .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
        let (v4, _) = parse_with_version(BashVersion::Bash4, src)
            .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
        let (v5, _) = parse_with_version(BashVersion::Bash5, src)
            .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
        assert_eq!(v3, SyntaxAcceptance::Rejected, "Bash3 must reject {src:?}");
        assert_eq!(v4, SyntaxAcceptance::Rejected, "Bash4 must reject {src:?}");
        assert_eq!(v5, SyntaxAcceptance::Accepted, "Bash5 must accept {src:?}");
    }
}

#[test]
fn f10_capabilities_match_runtime_fact_and_token_fact() {
    let adapter = factory::new(
        Settings::latest(),
        QuietKit,
        node_factory::new(QuietKit),
        lexical_scope_factory::new,
    );
    let caps = adapter.capabilities();
    assert_eq!(
        caps.supported_properties
            .without(SyntaxProperty::ConstantKey),
        caps.supported_properties
    );
    assert_eq!(
        caps.token_properties.without(SyntaxProperty::ConstantKey),
        caps.token_properties
    );
    assert_eq!(
        caps.token_properties.without(SyntaxProperty::BindingReads),
        caps.token_properties
    );
    assert_eq!(
        caps.token_properties.without(SyntaxProperty::ExpressionKey),
        caps.token_properties
    );
    assert_eq!(
        caps.token_properties.without(SyntaxProperty::ScopeId),
        caps.token_properties
    );
    assert_eq!(
        caps.token_properties.with(SyntaxProperty::StaticName),
        caps.token_properties
    );

    let (status, snap) = parse_with_version(BashVersion::Bash5, "echo hi\n")
        .unwrap_or_else(|err| panic!("unexpected error: {err:?}"));
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(snap.const_key_err, Some(WalkError::Unsupported));
    assert_ne!(snap.token_fact_checks.len(), 0_usize);
    for (prop, res) in &snap.token_fact_checks {
        if *prop == SyntaxProperty::StaticName {
            assert!(res.is_ok(), "StaticName token_fact must succeed");
        } else {
            assert_eq!(
                *res,
                Err(WalkError::Unsupported),
                "unsupported token property {prop:?} must return WalkError::Unsupported"
            );
        }
    }
}

/// Unescape a single-line TOML basic string literal from `cases.toml`.
fn unescape_toml_basic(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') | None => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[test]
fn shellcheck_corpus_all_132_rules_parse_and_validate_cleanly() {
    let rules_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("benchmarks/linters/shellcheck/rules");
    let entries = std::fs::read_dir(&rules_dir)
        .unwrap_or_else(|err| panic!("failed reading {rules_dir:?}: {err}"));
    let mut rule_count = 0_usize;
    let mut case_count = 0_usize;
    for entry in entries {
        let dir = entry.unwrap_or_else(|err| panic!("dir entry err: {err}"));
        let cases_path = dir.path().join("cases.toml");
        if !cases_path.is_file() {
            continue;
        }
        rule_count = rule_count.saturating_add(1_usize);
        let content = std::fs::read_to_string(&cases_path)
            .unwrap_or_else(|err| panic!("failed reading {cases_path:?}: {err}"));
        for line in content.lines() {
            let Some((_, rest)) = line.split_once(".sh\" = \"") else {
                continue;
            };
            let Some(raw_src) = rest.strip_suffix("\" }") else {
                continue;
            };
            let script = unescape_toml_basic(raw_src);
            let (status, _) = parse_with_version(BashVersion::Bash5, &script)
                .unwrap_or_else(|err| panic!("library error on {cases_path:?}: {err:?}"));
            assert_eq!(
                status,
                SyntaxAcceptance::Accepted,
                "expected ShellCheck case in {cases_path:?} to parse cleanly: {script:?}"
            );
            case_count = case_count.saturating_add(1_usize);
        }
    }
    assert_eq!(rule_count, 132_usize, "expected all 132 ShellCheck rules");
    assert!(
        case_count >= 400_usize,
        "expected >= 400 ShellCheck cases, got {case_count}"
    );
}
