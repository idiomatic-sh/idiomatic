//! Semantic, qualified-name, LEGB hoisting, and binding tests for `ruff_tree`.

use super::super::factory;
use super::{semantic_round2_test, semantic_round3_test};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{Settings, TargetVersion};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::{DiagnosticSpanList, NodeList};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, Offset, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Consumer that collects one property across every node of `target_kind`.
struct SemanticFactCollector {
    target_kind: u16,
    property: SyntaxProperty,
    values: Vec<Result<SyntaxValue, WalkError>>,
}

struct SemanticFactWalk<'a, T>(&'a mut SemanticFactCollector, &'a T);

impl<'a, T> From<(&'a mut SemanticFactCollector, &'a T)> for SemanticFactWalk<'a, T> {
    fn from((consumer, tree): (&'a mut SemanticFactCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for SemanticFactCollector {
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
        = SemanticFactWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for SemanticFactWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let facts = self.1.node(node);
            if facts.kind.0 == self.0.target_kind {
                self.0.values.push(self.1.fact(node, self.0.property));
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &child in kids.0.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

fn open_tree<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(NameText::from(file), ByteSlice::from(source))
}

fn collect_semantic_facts(
    node: Node,
    property: SyntaxProperty,
    file: &str,
    source: &[u8],
) -> Vec<Result<SyntaxValue, WalkError>> {
    let nodes = crate::domain::node::factory::new(QuietKit);
    let adapter = factory::new(Settings::latest(), QuietKit, nodes);
    let mut storage = adapter.storage();
    let mut collector = SemanticFactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(node)).0,
        property,
        values: Vec::new(),
    };
    assert_eq!(
        open_tree(&adapter, &mut collector, &mut storage, file, source),
        Ok(SyntaxAcceptance::Accepted)
    );
    collector.values
}

fn run_qualified_imports_and_shadowing() {
    let src = b"import asyncio as a\nfrom asyncio import timeout as t\na.timeout(1)\nt(2)\neval('x')\ndef f(eval):\n    eval('y')\neval = custom\neval('z')\n";
    let attrs = collect_semantic_facts(
        Node::Attribute,
        SyntaxProperty::QualifiedName,
        "qname.py",
        src,
    );
    assert_eq!(attrs, vec![Ok(SyntaxValue::Text("asyncio.timeout".into()))]);

    let names = collect_semantic_facts(Node::Name, SyntaxProperty::QualifiedName, "qname.py", src);
    assert_eq!(
        names,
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

fn run_qualified_legb_and_hoisting() {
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
        "[(walrus_out := i) for i in [2]]\n",
        "walrus_out\n",
        "from . import repr\n",
        "repr([])\n",
    );
    let names = collect_semantic_facts(
        Node::Name,
        SyntaxProperty::QualifiedName,
        "legb.py",
        src.as_bytes(),
    );
    let mut resolved = Vec::new();
    for item in &names {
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
}

fn run_qualified_shadowed_attr_nfkc_and_expr_key() {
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
    let attrs = collect_semantic_facts(
        Node::Attribute,
        SyntaxProperty::QualifiedName,
        "shadow.py",
        src.as_bytes(),
    );
    assert_eq!(
        attrs,
        vec![
            Ok(SyntaxValue::Absent),
            Ok(SyntaxValue::Absent),
            Ok(SyntaxValue::Text("os.fn".into())),
            Ok(SyntaxValue::Text("os.sep".into())),
        ]
    );

    let names = collect_semantic_facts(
        Node::Name,
        SyntaxProperty::QualifiedName,
        "win.py",
        b"raise WindowsError\n",
    );
    assert_eq!(
        names,
        vec![Ok(SyntaxValue::Text("builtins.WindowsError".into()))]
    );

    let py310_adapter = {
        let nodes = crate::domain::node::factory::new(QuietKit);
        factory::new(Settings::new(TargetVersion::Py310), QuietKit, nodes)
    };
    let mut py310_storage = py310_adapter.storage();
    let mut collector = SemanticFactCollector {
        target_kind: u16::MAX,
        property: SyntaxProperty::StaticName,
        values: Vec::new(),
    };
    assert_eq!(
        open_tree(
            &py310_adapter,
            &mut collector,
            &mut py310_storage,
            "py312.py",
            b"def f[T](x: T) -> T:\n    try:\n        return x\n    except* ValueError:\n        raise\n",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );

    let fns = collect_semantic_facts(
        Node::FunctionDef,
        SyntaxProperty::StaticName,
        "nfkc.py",
        "def __\u{1D422}\u{1D427}\u{1D422}\u{1D42D}__(self):\n    pass\n".as_bytes(),
    );
    assert_eq!(fns, vec![Ok(SyntaxValue::Text("__init__".into()))]);

    let keys = collect_semantic_facts(
        Node::BinOp,
        SyntaxProperty::ExpressionKey,
        "ekey.py",
        b"a = (0x10 + 'hi')\nb = 16 + \"hi\"\n",
    );
    assert_eq!(keys.len(), 2);
    assert_eq!(keys.first(), keys.get(1));
}

fn run_bindings_and_lambda_purity() {
    let src = b"import unused_mod\nimport used_mod\ndef f(unused_p, used_p):\n    x = used_mod\n    return len(used_p) + missing_var\n";
    let alias_reads =
        collect_semantic_facts(Node::Alias, SyntaxProperty::BindingReads, "bind.py", src);
    assert_eq!(
        alias_reads,
        vec![
            Ok(SyntaxValue::Number(0_i64.into())),
            Ok(SyntaxValue::Number(1_i64.into())),
        ]
    );

    let param_reads =
        collect_semantic_facts(Node::Arg, SyntaxProperty::BindingReads, "bind.py", src);
    assert_eq!(
        param_reads,
        vec![
            Ok(SyntaxValue::Number(0_i64.into())),
            Ok(SyntaxValue::Number(1_i64.into())),
        ]
    );

    let name_states =
        collect_semantic_facts(Node::Name, SyntaxProperty::BindingState, "bind.py", src);
    assert_eq!(
        name_states,
        vec![
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
            Ok(SyntaxValue::BindingState(BindingState::Builtin)),
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
            Ok(SyntaxValue::BindingState(BindingState::Unbound)),
        ]
    );

    let lam_pure = collect_semantic_facts(
        Node::Lambda,
        SyntaxProperty::ExpressionPure,
        "lam.py",
        b"a = lambda x: side_effect(x)\nb = lambda x=side_effect(): x\n",
    );
    assert_eq!(
        lam_pure,
        vec![
            Ok(SyntaxValue::Number(1_i64.into())),
            Ok(SyntaxValue::Number(0_i64.into())),
        ]
    );
}

fn run_bindings_delete_handler_and_deferred() {
    let states = collect_semantic_facts(
        Node::Name,
        SyntaxProperty::BindingState,
        "del_seq.py",
        b"x = 1\ndel x\nx\ndel type\ndel type\n",
    );
    assert_eq!(
        states,
        vec![
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
            Ok(SyntaxValue::BindingState(BindingState::Unbound)),
            Ok(SyntaxValue::BindingState(BindingState::Builtin)),
            Ok(SyntaxValue::BindingState(BindingState::Unbound)),
        ]
    );

    let class_reads = collect_semantic_facts(
        Node::Alias,
        SyntaxProperty::BindingReads,
        "class_exc.py",
        b"import v\nclass C:\n    try:\n        pass\n    except Exception as v:\n        pass\n    v\n",
    );
    assert_eq!(class_reads, vec![Ok(SyntaxValue::Number(1_i64.into()))]);

    let pyi_states = collect_semantic_facts(
        Node::Name,
        SyntaxProperty::BindingState,
        "forward.pyi",
        b"def f() -> Later: ...\nLater: int\n",
    );
    assert_eq!(
        pyi_states,
        vec![
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
            Ok(SyntaxValue::BindingState(BindingState::Builtin)),
        ]
    );

    let aug_states = collect_semantic_facts(
        Node::Name,
        SyntaxProperty::BindingState,
        "aug.py",
        b"v += 1\ndel v\n",
    );
    assert_eq!(
        aug_states,
        vec![
            Ok(SyntaxValue::BindingState(BindingState::Unbound)),
            Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration)),
        ]
    );
}

struct DiagCollector {
    diags: Vec<ByteSpan>,
}

struct DiagWalk<'a, T>(&'a mut DiagCollector, &'a T);

impl<'a, T> From<(&'a mut DiagCollector, &'a T)> for DiagWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DiagCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DiagCollector {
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
        self.diags.push(span);
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DiagWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DiagWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut diags = DiagnosticSpanList(Vec::new());
        self.1.semantic_diagnostics(&mut diags);
        self.0.diags.extend(diags.0);
        Ok(())
    }
}

fn collect_semantic_diags(file: &str, source: &[u8]) -> Vec<(u32, u32)> {
    let adapter = factory::new(
        Settings::new(TargetVersion::Py312),
        QuietKit,
        crate::domain::node::factory::new(QuietKit),
    );
    let mut storage = adapter.storage();
    let mut consumer = DiagCollector { diags: Vec::new() };
    let accepted = open_tree(&adapter, &mut consumer, &mut storage, file, source).unwrap();
    assert_eq!(accepted, SyntaxAcceptance::Accepted);
    consumer
        .diags
        .into_iter()
        .map(|span| (u32::from(span.start), u32::from(span.end)))
        .collect()
}

fn run_symtable_compile_checks() {
    assert_eq!(
        collect_semantic_diags("dup_param.py", b"def f(a, a): pass\n"),
        vec![(9, 10)]
    );
    assert_eq!(
        collect_semantic_diags("dup_kw.py", b"f(a=1, a=2)\n"),
        vec![(7, 10)]
    );
    assert_eq!(
        collect_semantic_diags("bare_star.py", b"*a = [1, 2]\n"),
        vec![(0, 2)]
    );
    assert_eq!(
        collect_semantic_diags("mod_nonlocal.py", b"nonlocal x\n"),
        vec![(0, 10)]
    );
    assert_eq!(
        collect_semantic_diags("conflict.py", b"def f():\n    global v\n    nonlocal v\n"),
        vec![(35, 36)]
    );
    assert_eq!(
        collect_semantic_diags("ann_global.py", b"def f():\n    x: int = 1\n    global x\n"),
        vec![(13, 14)]
    );
    assert_eq!(
        collect_semantic_diags("param_global.py", b"def f(x):\n    global x\n"),
        vec![(21, 22)]
    );
    assert_eq!(
        collect_semantic_diags("comp_walrus.py", b"xs = [i for i in items if (i := 0)]\n"),
        vec![(27, 28)]
    );
    assert_eq!(
        collect_semantic_diags("tp_walrus.py", b"class C[T: (Z := int)]: ...\n"),
        vec![(12, 20)]
    );
    assert_eq!(
        collect_semantic_diags(
            "future_walrus.py",
            b"from __future__ import annotations\ndef f(x: (a := int)): ...\n"
        ),
        vec![(45, 53)]
    );
    assert_eq!(
        collect_semantic_diags("match_or.py", b"match x:\n    case 1 | y: pass\n"),
        vec![(18, 23)]
    );
    assert_eq!(
        collect_semantic_diags("dup_kw_nfkc.py", "f(fi=1, \u{fb01}=2)\n".as_bytes()),
        vec![(8, 13)]
    );
    assert_eq!(
        collect_semantic_diags(
            "dup_kw_many.py",
            b"f(a=1, b=2, c=3, d=4, e=5, g=6, h=7, i=8, a=9)\n"
        ),
        vec![(42, 45)]
    );
    assert_eq!(
        collect_semantic_diags(
            "dup_param_nfkc.py",
            "def f(fi, \u{fb01}): pass\n".as_bytes()
        ),
        vec![(10, 13)]
    );
    assert_eq!(
        collect_semantic_diags(
            "dup_param_many.py",
            b"def f(a, b, c, d, e, g, h, i, a):\n    global i\n"
        ),
        vec![(30, 31), (45, 46)]
    );
}

fn run_value_reads_and_binding_target() {
    let del_src = b"x = 1\ndel x\ny = 2\nprint(y)\ndel y\n";
    let all_reads =
        collect_semantic_facts(Node::Name, SyntaxProperty::BindingReads, "r.py", del_src);
    let val_reads = collect_semantic_facts(
        Node::Name,
        SyntaxProperty::BindingValueReads,
        "r.py",
        del_src,
    );
    assert_eq!(
        all_reads.first(),
        Some(&Ok(SyntaxValue::Number(1_i64.into())))
    );
    assert_eq!(
        val_reads.first(),
        Some(&Ok(SyntaxValue::Number(0_i64.into())))
    );
    assert_eq!(
        all_reads.get(2),
        Some(&Ok(SyntaxValue::Number(2_i64.into())))
    );
    assert_eq!(
        val_reads.get(2),
        Some(&Ok(SyntaxValue::Number(1_i64.into())))
    );

    let target_src = b"from typing import NewType\nUserId = NewType('UserId', int)\nAlias = UserId\nLabel = 'hello'\nMut = 'a'\nMut = 'b'\nprint(Alias, Label, Mut)\n";
    let targets = collect_semantic_facts(
        Node::Name,
        SyntaxProperty::BindingTarget,
        "t.py",
        target_src,
    );
    assert!(targets.contains(&Ok(SyntaxValue::Text("typing.NewType".into()))));
    assert!(
        targets.contains(&Ok(SyntaxValue::Items(Box::new([SyntaxItem {
            span: ByteSpan {
                start: Offset::from(82),
                end: Offset::from(89),
            },
            key: SyntaxItemKey::Text("string".into()),
        }]))))
    );
    assert_eq!(targets.last(), Some(&Ok(SyntaxValue::Absent)));
}

fn run_stringized_carriers_deferred_scope_and_numeric_order() {
    let stub = b"from typing import TypeAlias, Union, Optional, Annotated, NamedTuple, TypedDict\nA = list['T']\nB = Union['T', int]\nC = Optional['T']\nD = Annotated['T', 'meta']\nE: TypeAlias = 'T'\nF = NamedTuple('F', [('a', 'T')])\nG = TypedDict('G', {'a': 'T'})\nclass H(list['int']): ...\n";
    let names = collect_semantic_facts(Node::Name, SyntaxProperty::StaticName, "s.pyi", stub);
    let t_count = names
        .iter()
        .filter(|val| matches!(val, Ok(SyntaxValue::Text(text)) if text.as_str() == "T"))
        .count();
    assert_eq!(t_count, 7);
    assert!(names.contains(&Ok(SyntaxValue::Text("int".into()))));

    let deferred = b"from typing import TypeVar\nT = TypeVar('T')\nclass C:\n    T = int\n    def m(self: T) -> T: ...\n";
    let decl_ids = collect_semantic_facts(Node::Name, SyntaxProperty::BindingId, "d.pyi", deferred);
    assert_eq!(decl_ids.get(4), decl_ids.first());

    let nums = b"x = (True, 1, False, 0, 0.0, -0.0, -True, -1)\n";
    let const_orders =
        collect_semantic_facts(Node::Constant, SyntaxProperty::NumericOrder, "n.py", nums);
    assert_eq!(const_orders.first(), const_orders.get(1));
    assert_eq!(const_orders.get(2), const_orders.get(3));
    let unary_orders =
        collect_semantic_facts(Node::UnaryOp, SyntaxProperty::NumericOrder, "n.py", nums);
    assert_eq!(const_orders.get(4), unary_orders.first());
    assert_eq!(unary_orders.get(1), unary_orders.get(2));
}

/// Semantic scenarios exercised against `PySemantic` through `ruff_tree`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    QualifiedImportsAndShadowing,
    QualifiedLegbAndHoisting,
    QualifiedShadowedAttrNfkcAndExprKey,
    BindingsAndLambdaPurity,
    QualifiedExprStmtWrapper,
    BindingsDeleteHandlerAndDeferred,
    SymtableCompileChecks,
    ValueReadsAndBindingTarget,
    StringizedCarriersDeferredScopeAndNumericOrder,
    Round2QualificationAndDifferentialFacts,
    Round2LocateAnnotationsAndTokenOrder,
    Round3EagerClassAndScopeInvalidation,
    Round3SourceEdgeIdentityAndWideLocate,
    Round3ExactWhitespaceMasks,
    Round3GlobalSynthesisAndExceptHandlerRedef,
}

type Input = Scenario;
type Value = ();
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("qualified_name_resolves_python_imports_builtins_and_shadowing"),
        word: Word::Succeeds,
        input: || Scenario::QualifiedImportsAndShadowing,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName(
            "qualified_name_enforces_cpython_legb_hoisting_defaults_class_skip_and_relative_imports",
        ),
        word: Word::Succeeds,
        input: || Scenario::QualifiedLegbAndHoisting,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("qualified_name_shadowed_attr_windows_error_match_value_nfkc_and_expr_key"),
        word: Word::Succeeds,
        input: || Scenario::QualifiedShadowedAttrNfkcAndExprKey,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("python_bindings_scope_id_and_lambda_purity_work_lazily"),
        word: Word::Succeeds,
        input: || Scenario::BindingsAndLambdaPurity,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("qualified_name_returns_absent_for_expr_stmt_wrappers"),
        word: Word::Succeeds,
        input: || Scenario::QualifiedExprStmtWrapper,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("cpython_bindings_delete_handler_cleanup_and_deferred_annotations"),
        word: Word::Succeeds,
        input: || Scenario::BindingsDeleteHandlerAndDeferred,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("cpython_symtable_compile_time_syntax_checks"),
        word: Word::Succeeds,
        input: || Scenario::SymtableCompileChecks,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("binding_value_reads_and_binding_target_semantics"),
        word: Word::Succeeds,
        input: || Scenario::ValueReadsAndBindingTarget,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("stringized_type_carriers_deferred_scope_and_numeric_order"),
        word: Word::Succeeds,
        input: || Scenario::StringizedCarriersDeferredScopeAndNumericOrder,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("round2_qualification_invalidation_and_differential_facts"),
        word: Word::Succeeds,
        input: || Scenario::Round2QualificationAndDifferentialFacts,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("round2_locate_annotations_and_canonical_token_order"),
        word: Word::Succeeds,
        input: || Scenario::Round2LocateAnnotationsAndTokenOrder,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("round3_eager_class_and_scope_invalidation"),
        word: Word::Succeeds,
        input: || Scenario::Round3EagerClassAndScopeInvalidation,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("round3_source_edge_identity_and_wide_locate"),
        word: Word::Succeeds,
        input: || Scenario::Round3SourceEdgeIdentityAndWideLocate,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("round3_exact_whitespace_masks"),
        word: Word::Succeeds,
        input: || Scenario::Round3ExactWhitespaceMasks,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("round3_global_synthesis_and_except_handler_redef"),
        word: Word::Succeeds,
        input: || Scenario::Round3GlobalSynthesisAndExceptHandlerRedef,
        expect: Expect::Value(()),
    },
];

fn subject(scenario: Input) {
    match scenario {
        Scenario::QualifiedImportsAndShadowing => run_qualified_imports_and_shadowing(),
        Scenario::QualifiedLegbAndHoisting => run_qualified_legb_and_hoisting(),
        Scenario::QualifiedShadowedAttrNfkcAndExprKey => {
            run_qualified_shadowed_attr_nfkc_and_expr_key();
        }
        Scenario::BindingsAndLambdaPurity => run_bindings_and_lambda_purity(),
        Scenario::QualifiedExprStmtWrapper => {
            let expr_stmts = collect_semantic_facts(
                Node::Expr,
                SyntaxProperty::QualifiedName,
                "stmt.py",
                b"eval\n",
            );
            assert_eq!(expr_stmts, vec![Ok(SyntaxValue::Absent)]);
        }
        Scenario::BindingsDeleteHandlerAndDeferred => run_bindings_delete_handler_and_deferred(),
        Scenario::SymtableCompileChecks => run_symtable_compile_checks(),
        Scenario::ValueReadsAndBindingTarget => run_value_reads_and_binding_target(),
        Scenario::StringizedCarriersDeferredScopeAndNumericOrder => {
            run_stringized_carriers_deferred_scope_and_numeric_order();
        }
        Scenario::Round2QualificationAndDifferentialFacts => {
            semantic_round2_test::run_qualification_invalidation_and_differential_facts();
        }
        Scenario::Round2LocateAnnotationsAndTokenOrder => {
            semantic_round2_test::run_locate_annotations_and_token_order();
        }
        Scenario::Round3EagerClassAndScopeInvalidation => {
            semantic_round3_test::run_round3_eager_class_and_scope_invalidation();
        }
        Scenario::Round3SourceEdgeIdentityAndWideLocate => {
            semantic_round3_test::run_round3_source_edge_identity_and_wide_locate();
        }
        Scenario::Round3ExactWhitespaceMasks => {
            semantic_round3_test::run_round3_exact_whitespace_masks();
        }
        Scenario::Round3GlobalSynthesisAndExceptHandlerRedef => {
            semantic_round3_test::run_round3_global_synthesis_and_except_handler_redef();
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |scenario| {
        subject(scenario);
        Ok(())
    });
}
