//! Behavioral, fact, dormancy, and adversarial tests for `ruff_tree`.

use super::factory;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{OperatorTag, SyntaxToken};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    FieldCode, Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
};
use std::sync::{Arc, Mutex};

/// Build a production `ruff_tree` adapter wired with Python's ASDL field services.
fn make_adapter<I>(kit: I) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
{
    let cells = ryo_provider_fixtures::cells(kit.clone());
    let nodes = crate::domain::node::factory::new(cells, kit.clone());
    let exprs = crate::domain::expression_fields::factory::new(kit.clone());
    let fields = crate::domain::node_fields::factory::new(kit.clone(), exprs);
    factory::new(Settings::default(), kit, fields, nodes)
}

/// Recording instruments capturing point names visited during a walk.
#[derive(Clone, Default)]
struct PointSpy {
    /// Recorded measurement point names.
    points: Arc<Mutex<Vec<String>>>,
}

impl Instruments for PointSpy {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.points
            .lock()
            .expect("spy lock")
            .push(<&str>::from(point).to_owned());
    }

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Consumer touching only root structure (never calling `tokens`, `comments`, or `fact`).
struct DormancyConsumer;

/// Bound walk for `DormancyConsumer`.
struct DormancyWalk<'a, T>(&'a T);

impl<'a, T> From<(&'a mut DormancyConsumer, &'a T)> for DormancyWalk<'a, T> {
    fn from((_consumer, tree): (&'a mut DormancyConsumer, &'a T)) -> Self {
        Self(tree)
    }
}

impl TreeConsumerServicePort for DormancyConsumer {
    fn finish_unreported(&mut self) {}

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DormancyWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DormancyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.0.root();
        let _facts = self.0.node(root);
        let mut children = Vec::new();
        self.0.children(root, &mut children);
        Ok(())
    }
}

/// Consumer collecting facts and operator tags for every node of a target kind.
struct FactCollector {
    /// Target kind bits to inspect.
    target_kind: u16,
    /// Property to query on matching nodes.
    property: SyntaxProperty,
    /// Collected property results.
    values: Vec<Result<SyntaxValue, WalkError>>,
    /// Collected operator tags.
    tags: Vec<OperatorTag>,
}

/// Bound walk for `FactCollector`.
struct FactWalk<'a, T>(&'a mut FactCollector, &'a T);

impl<'a, T> From<(&'a mut FactCollector, &'a T)> for FactWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FactCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FactCollector {
    fn finish_unreported(&mut self) {}

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FactWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FactWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind.0 == self.0.target_kind {
                self.0.tags.push(info.tag);
                self.0.values.push(self.1.fact(node, self.0.property));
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

fn open<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    source: &[u8],
    demand: TokenDemand,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(
        NameText::from(file),
        ByteSlice::from(source),
        demand,
        ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
    )
}

#[test]
fn ruff_tree_satisfies_shared_contract() {
    let adapter = make_adapter(QuietKit);
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
}

#[test]
fn lazy_tokens_comments_and_facts_stay_dormant_when_unqueried() {
    let spy = PointSpy::default();
    let adapter = make_adapter(spy.clone());
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer;
    let status = open(
        &adapter,
        &mut consumer,
        &mut storage,
        "dormant.py",
        b"# hi\ndef f():\n    return 1 + 2\n",
        TokenDemand::WithTokens,
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    let recorded = spy.points.lock().expect("spy lock");
    assert!(!recorded.iter().any(|point| point.contains(".tokens")));
    assert!(!recorded.iter().any(|point| point.contains(".comments")));
    assert!(!recorded.iter().any(|point| point.contains(".fact")));
}

#[test]
fn async_kinds_operator_tags_and_python_facts_resolve_directly() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    let mut async_fns = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::AsyncFunctionDef)).0,
        property: SyntaxProperty::StaticName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut async_fns,
            &mut storage,
            "async_mod.py",
            b"async def fetch():\n    return 1 + 2\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        async_fns.values,
        vec![Ok(SyntaxValue::Text("fetch".into()))]
    );

    let mut bin_ops = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::BinOp)).0,
        property: SyntaxProperty::ExpressionPure,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut bin_ops,
            &mut storage,
            "ops.py",
            b"a = 1 + 2\nb = f() * 3\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        bin_ops.tags,
        vec![
            OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(Token::Plus))),
            OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(Token::Star))),
        ]
    );
    assert_eq!(
        bin_ops.values,
        vec![
            Ok(SyntaxValue::Number(1_i64.into())),
            Ok(SyntaxValue::Number(0_i64.into())),
        ]
    );

    let mut strings = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Constant)).0,
        property: SyntaxProperty::StringDecoded,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut strings,
            &mut storage,
            "strs.py",
            b"x = 'a\\nb'\ny = r'raw'\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        strings.values,
        vec![
            Ok(SyntaxValue::Text("a\nb".into())),
            Ok(SyntaxValue::Text("raw".into())),
        ]
    );
}

#[test]
fn syntax_errors_and_invalid_utf8_report_rejected() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer;
    assert_eq!(
        open(
            &adapter,
            &mut consumer,
            &mut storage,
            "broken.py",
            b"def broken(:\n    pass\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Rejected)
    );
    assert_eq!(
        open(
            &adapter,
            &mut consumer,
            &mut storage,
            "bad_utf8.py",
            b"x = '\xff'\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Rejected)
    );
}

/// Consumer recording visited `(kind, field)` pairs and root tokens.
#[derive(Default)]
struct TreeCapture {
    nodes: Vec<(u16, FieldCode)>,
    tokens: Vec<SyntaxToken>,
}

struct TreeCaptureWalk<'a, T>(&'a mut TreeCapture, &'a T);

impl<'a, T> From<(&'a mut TreeCapture, &'a T)> for TreeCaptureWalk<'a, T> {
    fn from((consumer, tree): (&'a mut TreeCapture, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for TreeCapture {
    fn finish_unreported(&mut self) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = TreeCaptureWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for TreeCaptureWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        self.1.tokens(
            root,
            ryo_language::walk::concepts::syntax_tree::schema::TokenSelection::All,
            &mut self.0.tokens,
        );
        let mut stack = vec![root];
        let mut children = Vec::new();
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            self.0.nodes.push((info.kind.0, info.field));
            children.clear();
            self.1.children(node, &mut children);
            for child in children.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

#[test]
fn standalone_impure_expressions_mapping_fields_fstring_spec_and_trailing_tokens() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    let mut calls = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Call)).0,
        property: SyntaxProperty::ExpressionPure,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut calls,
            &mut storage,
            "call.py",
            b"f()\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(calls.values, vec![Ok(SyntaxValue::Number(0_i64.into()))]);

    let mut tree_capture = TreeCapture::default();
    assert_eq!(
        open(
            &adapter,
            &mut tree_capture,
            &mut storage,
            "edge.py",
            b"match d:\n    case {1: a, 2: b}:\n        s = f'{x:>{w}}'   ",
            TokenDemand::WithTokens,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let node_index =
        crate::domain::node::factory::new(ryo_provider_fixtures::cells(QuietKit), QuietKit);
    let keys_code = node_index.field_code(Field::Keys);
    let patterns_code = node_index.field_code(Field::Patterns);
    let spec_code = node_index.field_code(Field::FormatSpec);
    let key_count = tree_capture
        .nodes
        .iter()
        .filter(|(_, field)| *field == keys_code)
        .count();
    let pat_count = tree_capture
        .nodes
        .iter()
        .filter(|(_, field)| *field == patterns_code)
        .count();
    let has_format_spec = tree_capture.nodes.iter().any(|(kind, field)| {
        *kind == syntax_types::kind_bits(Kind::Node(Node::JoinedStr)).0 && *field == spec_code
    });
    assert_eq!(key_count, 2);
    assert_eq!(pat_count, 2);
    assert!(has_format_spec);
    assert!(
        tree_capture
            .tokens
            .iter()
            .any(|tok| u32::from(tok.span.end) == 58)
    );
}

#[derive(Default)]
struct TokenPresenceChecker {
    checked: usize,
    whitespace_count: usize,
    zero_width_dedent_count: usize,
}

struct TokenPresenceWalk<'a, T>(&'a mut TokenPresenceChecker, &'a T);

impl<'a, T> From<(&'a mut TokenPresenceChecker, &'a T)> for TokenPresenceWalk<'a, T> {
    fn from((consumer, tree): (&'a mut TokenPresenceChecker, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for TokenPresenceChecker {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ryo_language::ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = TokenPresenceWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for TokenPresenceWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let whitespace_kind = crate::domain::syntax::types::kind_bits(Kind::Extra(
            crate::domain::extras::types::Extra::Whitespace,
        ));
        let dedent_kind = crate::domain::syntax::types::kind_bits(Kind::Token(Token::Dedent));
        let mut children = Vec::new();
        let mut toks = Vec::new();
        while let Some(node) = stack.pop() {
            toks.clear();
            self.1.tokens(
                node,
                ryo_language::walk::concepts::syntax_tree::schema::TokenSelection::All,
                &mut toks,
            );
            for tok in &toks {
                assert_eq!(self.1.has_token_kind(tok.kind), ryo_language::Flag::Raised);
                if tok.kind == whitespace_kind && tok.span.start < tok.span.end {
                    self.0.whitespace_count += 1;
                }
                if tok.kind == dedent_kind && tok.span.start == tok.span.end {
                    self.0.zero_width_dedent_count += 1;
                }
                self.0.checked += 1;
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

#[test]
fn token_presence_mask_covers_whitespace_and_zero_width_dedent_tokens() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut checker = TokenPresenceChecker::default();
    let src = b"def f():\n    x = 1\ny = 2\n";
    assert_eq!(
        open(
            &adapter,
            &mut checker,
            &mut storage,
            "indent.py",
            src,
            TokenDemand::WithTokens,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(checker.checked >= 6);
    assert!(checker.whitespace_count >= 1);
    assert!(checker.zero_width_dedent_count >= 1);
}

#[test]
fn qualified_name_resolves_python_imports_builtins_and_shadowing() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src = b"import asyncio as a\nfrom asyncio import timeout as t\na.timeout(1)\nt(2)\neval('x')\ndef f(eval):\n    eval('y')\neval = custom\neval('z')\n";
    let mut attr_collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Attribute)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut attr_collector,
            &mut storage,
            "qname.py",
            src,
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        attr_collector.values,
        vec![Ok(SyntaxValue::Text("asyncio.timeout".into()))]
    );

    let mut name_collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Name)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut name_collector,
            &mut storage,
            "qname.py",
            src,
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        name_collector.values,
        vec![
            Ok(SyntaxValue::Text("asyncio".into())),
            Ok(SyntaxValue::Text("asyncio.timeout".into())),
            Ok(SyntaxValue::Text("builtins.eval".into())),
            Ok(SyntaxValue::Absent),
            Ok(SyntaxValue::Absent),
            Ok(SyntaxValue::Absent),
            Ok(SyntaxValue::Absent),
        ]
    );
}

#[test]
fn qualified_name_enforces_cpython_legb_hoisting_defaults_class_skip_and_relative_imports() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src = concat!(
        "import math as x\n",
        "def hoisted():\n",
        "    eval('a')\n",
        "    eval = 1\n",
        "def defaults(arg=eval):\n",
        "    eval = 2\n",
        "    return eval\n",
        "class Box:\n",
        "    eval = 3\n",
        "    y = eval\n",
        "    def method(self):\n",
        "        return eval('b')\n",
        "def outer(x):\n",
        "    def inner():\n",
        "        global x\n",
        "        return x.sqrt\n",
        "def unused_global_write():\n",
        "    global x\n",
        "    x = 0\n",
        "x.sqrt(4)\n",
        "def nonlocal_rebind():\n",
        "    import math as m\n",
        "    def inner():\n",
        "        nonlocal m\n",
        "        import cmath as m\n",
        "        return m\n",
        "def walrus_and_del():\n",
        "    arr[eval('c')] = (len := 1)\n",
        "    del open\n",
        "    return (len, open)\n",
        "len = 0\n",
        "del len\n",
        "len([])\n",
        "len = 1\n",
        "def del_global():\n",
        "    global len\n",
        "    del len\n",
        "    return len\n",
        "len([])\n",
        "g = lambda: (len, [(len := i) for i in (1,)])\n",
        "[(x := i) for i in [2]]\n",
        "x\n",
        "from . import repr\n",
        "repr([])\n",
    );
    let mut names = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Name)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut names,
            &mut storage,
            "legb.py",
            src.as_bytes(),
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    // Verify EVERY collected result is `Ok(...)` (never swallow errors) and inspect non-Absent names.
    let mut resolved = Vec::new();
    for item in &names.values {
        match item {
            Ok(SyntaxValue::Text(text)) => resolved.push(text.as_str()),
            Ok(SyntaxValue::Absent) => {}
            other => panic!("unexpected QualifiedName result: {other:?}"),
        }
    }
    assert_eq!(
        resolved,
        vec![
            "builtins.eval",
            "builtins.eval",
            "math",
            "math",
            "cmath",
            "builtins.eval",
            "builtins.len",
            "builtins.len",
        ]
    );

    // Ensure `Stmt::Expr` wrappers sharing a span with `Expr::Name` return `Absent` (no span leak).
}

#[test]
fn qualified_name_shadowed_attr_windows_error_match_value_nfkc_and_expr_key() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    // Shadowed import + unresolved attr must return Absent; late module import + WindowsError + MatchValue must resolve.
    let src = concat!(
        "from . import typing\n",
        "x = typing.Optional\n",
        "y = unresolved_mod.Attr\n",
        "def f():\n",
        "    return (late_mod.fn(), WindowsError)\n",
        "import os as late_mod\n",
        "match v:\n",
        "    case late_mod.sep:\n",
        "        pass\n",
    );
    let mut attrs = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Attribute)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut attrs,
            &mut storage,
            "shadow.py",
            src.as_bytes(),
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        attrs.values,
        vec![
            Ok(SyntaxValue::Absent),
            Ok(SyntaxValue::Absent),
            Ok(SyntaxValue::Text("os.fn".into())),
            Ok(SyntaxValue::Text("os.sep".into())),
        ]
    );

    let mut names = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Name)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut names,
            &mut storage,
            "win.py",
            b"raise WindowsError\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        names.values,
        vec![Ok(SyntaxValue::Text("builtins.WindowsError".into()))]
    );

    // Py3.11 except* and PEP 695 syntax must be Accepted even under Py310 target settings.
    let py310_adapter = {
        let cells = ryo_provider_fixtures::cells(QuietKit);
        let nodes = crate::domain::node::factory::new(cells, QuietKit);
        let exprs = crate::domain::expression_fields::factory::new(QuietKit);
        let fields = crate::domain::node_fields::factory::new(QuietKit, exprs);
        factory::new(
            Settings::new(crate::settings::PythonTargetVersion::Py310),
            QuietKit,
            fields,
            nodes,
        )
    };
    let mut py310_storage = py310_adapter.storage();
    let mut consumer = DormancyConsumer;
    assert_eq!(
        open(
            &py310_adapter,
            &mut consumer,
            &mut py310_storage,
            "py312.py",
            b"def f[T](x: T) -> T:\n    try:\n        return x\n    except* ValueError:\n        raise\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );

    // PEP 3131 NFKC normalization on StaticName + canonical ExpressionKey.
    let mut fns = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::FunctionDef)).0,
        property: SyntaxProperty::StaticName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut fns,
            &mut storage,
            "nfkc.py",
            "def __\u{1D422}\u{1D427}\u{1D422}\u{1D42D}__(self):\n    pass\n".as_bytes(),
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(fns.values, vec![Ok(SyntaxValue::Text("__init__".into()))]);

    let mut keys = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::BinOp)).0,
        property: SyntaxProperty::ExpressionKey,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut keys,
            &mut storage,
            "ekey.py",
            b"a = (0x10 + 'hi')\nb = 16 + \"hi\"\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(keys.values.len(), 2);
    assert_eq!(keys.values[0], keys.values[1]);
}

#[test]
fn python_bindings_scope_id_and_lambda_purity_work_lazily() {
    use ryo_language::walk::concepts::syntax_stream::schema::BindingState;

    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    // Unused import, read variable, builtin, unbound name, and unused parameter.
    let src = b"import unused_mod\nimport used_mod\ndef f(unused_p, used_p):\n    x = used_mod\n    return len(used_p) + missing_var\n";
    let mut alias_reads = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Alias)).0,
        property: SyntaxProperty::BindingReads,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut alias_reads,
            &mut storage,
            "bind.py",
            src,
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        alias_reads.values,
        vec![
            Ok(SyntaxValue::Number(0_i64.into())),
            Ok(SyntaxValue::Number(1_i64.into())),
        ]
    );

    let mut param_reads = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Arg)).0,
        property: SyntaxProperty::BindingReads,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut param_reads,
            &mut storage,
            "bind.py",
            src,
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        param_reads.values,
        vec![
            Ok(SyntaxValue::Number(0_i64.into())),
            Ok(SyntaxValue::Number(1_i64.into())),
        ]
    );

    let mut name_states = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Name)).0,
        property: SyntaxProperty::BindingState,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut name_states,
            &mut storage,
            "bind.py",
            src,
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        name_states.values,
        vec![
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)), // x
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)), // used_mod
            Ok(SyntaxValue::BindingState(BindingState::Builtin)),           // len
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)), // used_p
            Ok(SyntaxValue::BindingState(BindingState::Unbound)),           // missing_var
        ]
    );

    // Lambda creation is pure even when body calls a function, unless default argument is impure.
    let mut lam_pure = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Lambda)).0,
        property: SyntaxProperty::ExpressionPure,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut lam_pure,
            &mut storage,
            "lam.py",
            b"a = lambda x: side_effect(x)\nb = lambda x=side_effect(): x\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        lam_pure.values,
        vec![
            Ok(SyntaxValue::Number(1_i64.into())),
            Ok(SyntaxValue::Number(0_i64.into())),
        ]
    );
}

#[test]
fn qualified_name_returns_absent_for_expr_stmt_wrappers() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut expr_stmts = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Expr)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut expr_stmts,
            &mut storage,
            "stmt.py",
            b"eval\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(expr_stmts.values, vec![Ok(SyntaxValue::Absent)]);
}

#[test]
fn operator_returns_present_span_for_python_expressions() {
    struct OpCollector {
        ops: Vec<String>,
        src: &'static str,
    }
    struct OpWalk<'a, T>(&'a mut OpCollector, &'a T);
    impl<'a, T> From<(&'a mut OpCollector, &'a T)> for OpWalk<'a, T> {
        fn from((c, t): (&'a mut OpCollector, &'a T)) -> Self { Self(c, t) }
    }
    impl TreeConsumerServicePort for OpCollector {
        fn finish_unreported(&mut self) {}
        type Walk<'a, T: SyntaxTreeServicePort + 'a> = OpWalk<'a, T> where Self: 'a;
    }
    impl<T: SyntaxTreeServicePort> TreeWalkServicePort for OpWalk<'_, T> {
        fn run(&mut self) -> Result<(), WalkError> {
            let mut stack = vec![self.1.root()];
            let mut kids = Vec::new();
            while let Some(node) = stack.pop() {
                if let ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Present { span, .. } = self.1.operator(node) {
                    let lo = usize::try_from(u32::from(span.start)).unwrap_or(0);
                    let hi = usize::try_from(u32::from(span.end)).unwrap_or(0);
                    self.0.ops.push(self.0.src[lo..hi].to_owned());
                }
                kids.clear();
                self.1.children(node, &mut kids);
                for &k in kids.iter().rev() { stack.push(k); }
            }
            Ok(())
        }
    }
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src = "a = 1 + 2\nb += 3\nc = not x\nd = y == z\n";
    let mut col = OpCollector { ops: Vec::new(), src };
    assert_eq!(open(&adapter, &mut col, &mut storage, "ops.py", src.as_bytes(), TokenDemand::NodesOnly), Ok(SyntaxAcceptance::Accepted));
    assert_eq!(col.ops, vec!["+", "+=", "not", "=="]);
}
