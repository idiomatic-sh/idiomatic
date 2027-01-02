//! Adversarial Round 2 regression proofs for R2.06, R2.07, R2.16, and R2.18 in `oxc_tree`.

use super::super::factory as oxc_tree_factory;
use super::super::schemas;
use super::adapter_probe_test::{self, NoopLex, UnitDecoder};
use super::early_syntax;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, SyntaxFactBytesView};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance, SyntaxProperty};
use std::fmt::Write as _;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

/// Minimal consumer recording syntax diagnostics and accepted walk count.
#[derive(Default)]
pub(super) struct RejectProbe {
    /// Emitted diagnostic spans.
    pub(super) spans: Vec<ByteSpan>,
    /// Number of accepted walks.
    pub(super) walks: usize,
}

/// Bound walk for `RejectProbe`.
pub(super) struct RejectProbeWalk<'a, T>(&'a mut RejectProbe, &'a T);

impl<'a, T> From<(&'a mut RejectProbe, &'a T)> for RejectProbeWalk<'a, T> {
    fn from((consumer, tree): (&'a mut RejectProbe, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for RejectProbe {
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
        self.spans.push(span);
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RejectProbeWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for RejectProbeWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let _root = self.1.root();
        self.0.walks += 1;
        Ok(())
    }
}

macro_rules! impl_tree_consumer {
    ($consumer:ty, $walk:ident) => {
        impl<'a, T> From<(&'a mut $consumer, &'a T)> for $walk<'a, T> {
            fn from((consumer, tree): (&'a mut $consumer, &'a T)) -> Self {
                Self(consumer, tree)
            }
        }
        impl TreeConsumerServicePort for $consumer {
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
                = $walk<'a, T>
            where
                Self: 'a;
            type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
                = NoopLex
            where
                Self: 'a;
        }
    };
}

/// Consumer recording `FlowReachable` values for every `CallExpression` by callee identifier name.
struct CallReachConsumer {
    calls: Vec<(String, i64)>,
}
struct CallReachWalk<'a, T>(&'a mut CallReachConsumer, &'a T);
impl_tree_consumer!(CallReachConsumer, CallReachWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CallReachWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let call_kind = syntax_types::kind_bits(Kind::Node(Node::CallExpression));
        let mut children = NodeList(Vec::new());
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            if facts.kind != call_kind {
                continue;
            }
            children.0.clear();
            self.1.children(node, &mut children);
            let Some(&callee) = children.0.first() else {
                continue;
            };
            let SyntaxValue::Text(name) = self.1.fact(callee, SyntaxProperty::StaticName)? else {
                continue;
            };
            let SyntaxValue::Number(reach) = self.1.fact(node, SyntaxProperty::FlowReachable)?
            else {
                panic!("FlowReachable must return Number");
            };
            self.0.calls.push((name.to_string(), i64::from(reach)));
        }
        Ok(())
    }
}

struct AllNodesReachConsumer {
    total_nodes: usize,
    dead_expr_stmts: usize,
    dead_idents: usize,
    live_returns: usize,
}
struct AllNodesReachWalk<'a, T>(&'a mut AllNodesReachConsumer, &'a T);
impl_tree_consumer!(AllNodesReachConsumer, AllNodesReachWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for AllNodesReachWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let expr_stmt_kind = syntax_types::kind_bits(Kind::Node(Node::ExpressionStatement));
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let ret_kind = syntax_types::kind_bits(Kind::Node(Node::ReturnStatement));
        for (node, facts) in adapter_probe_test::collect_nodes(self.1) {
            let SyntaxValue::Number(reach) = self.1.fact(node, SyntaxProperty::FlowReachable)?
            else {
                panic!("FlowReachable must return Number");
            };
            let reach_val = i64::from(reach);
            self.0.total_nodes += 1;
            if facts.kind == expr_stmt_kind && reach_val == 0 {
                self.0.dead_expr_stmts += 1;
            } else if facts.kind == ident_kind && reach_val == 0 {
                self.0.dead_idents += 1;
            } else if facts.kind == ret_kind && reach_val == 1 {
                self.0.live_returns += 1;
            } else {
                // Other node kinds are exercised by total_nodes.
            }
        }
        Ok(())
    }
}

struct ReentrantBytesConsumer {
    string_pairs: Vec<(String, String)>,
    qname_pairs: Vec<(String, String)>,
}
struct ReentrantBytesWalk<'a, T>(&'a mut ReentrantBytesConsumer, &'a T);
impl_tree_consumer!(ReentrantBytesConsumer, ReentrantBytesWalk);

fn fact_utf8<T: SyntaxTreeServicePort>(
    tree: &T,
    node: T::Node,
    prop: SyntaxProperty,
) -> Result<String, WalkError> {
    let fact = tree.fact_bytes(node, prop)?;
    let SyntaxFactBytesView::Bytes(bytes) = SyntaxFactBytesView::from(&fact) else {
        panic!("expected {prop:?} fact_bytes");
    };
    Ok(str::from_utf8(<&[u8]>::from(bytes))
        .expect("utf8")
        .to_owned())
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ReentrantBytesWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let literal_kind = syntax_types::kind_bits(Kind::Node(Node::Literal));
        let member_kind = syntax_types::kind_bits(Kind::Node(Node::MemberExpression));
        let nodes = adapter_probe_test::collect_nodes(self.1);
        let literals: Vec<T::Node> = nodes
            .iter()
            .filter_map(|&(node, facts)| (facts.kind == literal_kind).then_some(node))
            .collect();
        assert!(literals.len() >= 4);
        self.0.string_pairs.push((
            fact_utf8(self.1, literals[2], SyntaxProperty::StringDecoded)?,
            fact_utf8(self.1, literals[3], SyntaxProperty::StringDecoded)?,
        ));
        let members: Vec<T::Node> = nodes
            .iter()
            .filter_map(|&(node, facts)| (facts.kind == member_kind).then_some(node))
            .collect();
        assert!(members.len() >= 2);
        self.0.qname_pairs.push((
            fact_utf8(self.1, members[0], SyntaxProperty::QualifiedName)?,
            fact_utf8(self.1, members[1], SyntaxProperty::QualifiedName)?,
        ));
        Ok(())
    }
}

pub(super) fn collect_call_reach(file: &str, src: &str) -> Vec<(String, i64)> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = CallReachConsumer { calls: Vec::new() };
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from(file),
        ByteSlice::from(src.as_bytes()),
    )
    .expect("valid test fixture must be accepted");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    consumer.calls
}

pub(super) fn assert_matches_oxc_semantic_early_errors(
    file: &str,
    src: &str,
    expect_rejected: bool,
) {
    let dialect = schemas::dialect_of(NameText::from(file)).expect("known dialect");
    let source_type = schemas::source_type_of(dialect).expect("source type");
    let alloc = Allocator::new();
    let parsed = Parser::new(&alloc, src, source_type)
        .with_options(schemas::parse_options())
        .parse();
    assert!(
        !parsed.panicked && parsed.diagnostics.is_empty(),
        "expected parser acceptance for {file}"
    );
    let mut pure_spans = Vec::new();
    let absent = early_syntax::collect(&parsed.program, &mut pure_spans)
        .expect("early syntax check succeeds");
    assert_eq!(
        absent[syntax_types::kind_bits(Kind::Node(Node::Program))],
        Flag::Lowered
    );
    let sem_errors = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .build(&parsed.program)
        .diagnostics;
    assert_eq!(
        !pure_spans.is_empty(),
        expect_rejected,
        "pure-AST early_syntax verdict mismatch for {file}"
    );
    assert_eq!(
        !sem_errors.is_empty(),
        expect_rejected,
        "oxc_semantic parity mismatch for {file}"
    );
}

fn run_r2_06_duplicate_lexical_redeclarations() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    for (file, src) in [
        ("dup_let.ts", "let dup = 1; let dup = 2;\n"),
        ("dup_const.ts", "const a = 1; const a = 2;\n"),
        ("let_then_var.ts", "let x = 1; var x = 2;\n"),
        ("var_then_let.ts", "var x = 1; let x = 2;\n"),
        ("block_fn_let.ts", "{ function f() {} let f = 1; }\n"),
        ("param_let.ts", "function f(x: number) { let x = 1; }\n"),
        ("dup_class.ts", "class C {} class C {}\n"),
        (
            "dup_import.ts",
            "import { a } from 'm'; import { a } from 'n';\n",
        ),
        (
            "switch_let.ts",
            "switch (1) { case 1: let k = 1; break; case 2: let k = 2; break; }\n",
        ),
        ("catch_let.ts", "try {} catch (e) { let e = 1; }\n"),
        (
            "catch_destr_var.ts",
            "try {} catch ({ e }) { var e = 1; }\n",
        ),
        (
            "for_let_hoist_var.ts",
            "for (let i = 0; ;) { var i = 1; }\n",
        ),
        (
            "jsx_callback_dup.tsx",
            "const el = <button onClick={() => { let dup = 1; let dup = 2; }} />;\n",
        ),
        (
            "js_module_import_let.mjs",
            "import a from 'm'; let a = 1;\n",
        ),
        ("js_module_dup_fn.mjs", "function f() {} function f() {}\n"),
    ] {
        assert_matches_oxc_semantic_early_errors(file, src, true);
        let mut probe = RejectProbe::default();
        let res = adapter_probe_test::open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from(file),
            ByteSlice::from(src.as_bytes()),
        );
        assert_eq!(
            res,
            Err(WalkError::Rejected),
            "expected rejection for {file}"
        );
        assert_ne!(probe.spans.len(), 0, "expected diagnostic span for {file}");
        assert_eq!(probe.walks, 0, "expected zero walks for {file}");
    }

    for (file, src) in [
        (
            "ts_overloads.ts",
            "function f(x: number): void;\nfunction f(x: string): void;\nfunction f(x: number | string) {}\n",
        ),
        (
            "ts_interface_merge.ts",
            "interface I { a: number; }\ninterface I { b: string; }\n",
        ),
        (
            "ts_class_iface.ts",
            "class C {}\ninterface C { x: number; }\n",
        ),
        (
            "ts_ambient_ns.ts",
            "namespace N { export interface A {} }\nconst N = 1;\n",
        ),
        ("ts_type_and_value.ts", "type T = number;\nconst T = 1;\n"),
        ("var_redecl.ts", "var v = 1; var v = 2;\n"),
        ("block_shadow.ts", "{ let x = 1; } { let x = 2; }\n"),
        ("for_shadow.ts", "for (let i = 0; ;) { let i = 1; }\n"),
        ("catch_var.ts", "try {} catch (e) { var e = 1; }\n"),
        (
            "ts_import_value_merge.ts",
            "import { Foo } from 'm';\nconst Foo = 1;\n",
        ),
        ("ts_enum_merge.ts", "enum E { A }\nenum E { B }\n"),
        (
            "named_fn_expr_param.ts",
            "const g = function n(n: number) { return n; };\n",
        ),
    ] {
        assert_matches_oxc_semantic_early_errors(file, src, false);
        let mut probe = RejectProbe::default();
        let res = adapter_probe_test::open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from(file),
            ByteSlice::from(src.as_bytes()),
        )?;
        assert_eq!(res, SyntaxAcceptance::Accepted);
        assert_eq!(probe.spans.len(), 0, "expected no diagnostics for {file}");
        assert_eq!(probe.walks, 1, "expected 1 walk for {file}");
    }
    Ok("r2_06_ok")
}

fn run_r2_07_abrupt_finally() -> Result<Value, Failure> {
    assert_eq!(
        collect_call_reach(
            "finally_break_overrides_return.ts",
            "function f() { while (true) { try { return; } finally { break; } } live(); }\n",
        ),
        vec![(String::from("live"), 1)]
    );
    assert_eq!(
        collect_call_reach(
            "finally_return_overrides_break.ts",
            "function f() { while (true) { try { break; } finally { return; } } dead(); }\n",
        ),
        vec![(String::from("dead"), 0)]
    );
    assert_eq!(
        collect_call_reach(
            "finally_labeled_and_continue.ts",
            concat!(
                "function f(cond: boolean) {\n",
                "  outer: while (true) { try { return; } finally { break outer; } }\n",
                "  liveAfterOuter();\n",
                "  lbl: { try { return; } finally { break lbl; } }\n",
                "  liveAfterLabel();\n",
                "  do { try { return; } finally { continue; } } while (cond);\n",
                "  liveAfterDo();\n",
                "  while (true) { try { break; } finally { if (cond) { return; } } }\n",
                "  liveAfterCondFinally();\n",
                "}\n",
            ),
        ),
        vec![
            (String::from("liveAfterOuter"), 1),
            (String::from("liveAfterLabel"), 1),
            (String::from("liveAfterDo"), 1),
            (String::from("liveAfterCondFinally"), 1),
        ]
    );
    Ok("r2_07_finally_ok")
}

fn run_r2_07_jsx_callbacks() -> Result<Value, Failure> {
    let jsx_calls = collect_call_reach(
        "jsx_callbacks.tsx",
        concat!(
            "const a = <button onClick={() => { liveJsxAttr(); return; deadJsxAttr(); }} />;\n",
            "const b = <><span>{(() => { liveJsxChild(); return; deadJsxChild(); })()}</span></>;\n",
            "function deadOuter() {\n",
            "  return;\n",
            "  <button onClick={() => { liveInsideDeadJsx(); return; deadInsideDeadJsx(); }} />;\n",
            "}\n",
        ),
    );
    assert_eq!(
        jsx_calls,
        vec![
            (String::from("liveJsxAttr"), 1),
            (String::from("deadJsxAttr"), 0),
            (String::from("liveJsxChild"), 1),
            (String::from("deadJsxChild"), 0),
            (String::from("liveInsideDeadJsx"), 1),
            (String::from("deadInsideDeadJsx"), 0),
        ]
    );
    Ok("r2_07_jsx_ok")
}

fn run_r2_16_reachability_5000() -> Result<Value, Failure> {
    const DEAD_STMTS: usize = 5_000_usize;
    let mut source = String::with_capacity(DEAD_STMTS * 16_usize + 64_usize);
    source.push_str("function big() {\n  return;\n");
    for idx in 0_usize..DEAD_STMTS {
        writeln!(source, "  s{idx}();").expect("write dead call");
    }
    source.push_str("}\n");

    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = AllNodesReachConsumer {
        total_nodes: 0,
        dead_expr_stmts: 0,
        dead_idents: 0,
        live_returns: 0,
    };
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("scale_reach.ts"),
        ByteSlice::from(source.as_bytes()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.live_returns, 1);
    assert_eq!(consumer.dead_expr_stmts, DEAD_STMTS);
    assert_eq!(consumer.dead_idents, DEAD_STMTS);
    assert!(consumer.total_nodes > DEAD_STMTS * 3);
    Ok("r2_16_ok")
}

fn run_r2_18_reentrant_bytes() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = ReentrantBytesConsumer {
        string_pairs: Vec::new(),
        qname_pairs: Vec::new(),
    };
    let source = concat!(
        "import * as fs from 'node:fs';\n",
        "import { join as j } from 'node:path';\n",
        "const a = \"hello\\nworld\\t!\";\n",
        "const b = \"second\\u0021line\";\n",
        "fs.readFileSync(a);\n",
        "j.call(b);\n",
    );
    let status = adapter_probe_test::open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("reentrant.ts"),
        ByteSlice::from(source.as_bytes()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(
        consumer.string_pairs,
        vec![(String::from("hello\nworld\t!"), String::from("second!line"))]
    );
    assert_eq!(
        consumer.qname_pairs,
        vec![(
            String::from("node:fs.readFileSync"),
            String::from("node:path.join.call")
        )]
    );
    Ok("r2_18_ok")
}

fn run_r3_08_binding_defaults_and_keys() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    for (file, src) in [
        (
            "destr_default_dup.js",
            "const { cb = () => { let x; let x; } } = {};\n",
        ),
        (
            "destr_computed_key_dup.js",
            "const { [(() => { let x; let x; })()]: v } = {};\n",
        ),
        (
            "assign_default_dup.js",
            "let cb; ({ cb = () => { let x; let x; } } = {});\n",
        ),
        ("hoisted_var_then_let.js", "{ { var x; } let x; }\n"),
        ("let_then_nested_var.js", "{ let x; { { var x; } } }\n"),
    ] {
        assert_matches_oxc_semantic_early_errors(file, src, true);
        let mut probe = RejectProbe::default();
        let res = adapter_probe_test::open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from(file),
            ByteSlice::from(src.as_bytes()),
        );
        assert_eq!(
            res,
            Err(WalkError::Rejected),
            "expected rejection for {file}"
        );
        assert_ne!(probe.spans.len(), 0);
    }

    let calls = collect_call_reach(
        "destr_default_reach.js",
        "
const {
    cb = () => {
        liveDefault();
        return;
        deadDefault();
    },
    [(() => {
        liveKey();
        return;
        deadKey();
    })()]: v,
} = {};
",
    );
    assert_eq!(
        calls,
        vec![
            (String::from("liveDefault"), 1),
            (String::from("deadDefault"), 0),
            (String::from("liveKey"), 1),
            (String::from("deadKey"), 0),
        ]
    );
    Ok("r3_08_defaults_ok")
}

fn run_r3_08_chained_labels() -> Result<Value, Failure> {
    let calls = collect_call_reach(
        "chained_loop_labels.js",
        "
function f() {
    outer: inner: do {
        try {
            return;
        } finally {
            continue outer;
        }
    } while (false);
    live();
}

function g() {
    outer: while (true) {
        try {
            inner: while (true) {
                try {
                    break outer;
                } finally {
                    break inner;
                }
            }
        } finally {
        }
    }
    deadAfterOverriddenOuter();
}
",
    );
    assert_eq!(
        calls,
        vec![
            (String::from("live"), 1),
            (String::from("deadAfterOverriddenOuter"), 0),
        ]
    );
    Ok("r3_08_labels_ok")
}

fn run_r3_07_linear_scaling() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    let mut deep_var = String::with_capacity(16_384);
    deep_var.push_str("function deepVars() {\n");
    for _ in 0..500_usize {
        deep_var.push('{');
    }
    for var_idx in 0..200_usize {
        writeln!(deep_var, "var v{var_idx} = {var_idx};").expect("write var");
    }
    for _ in 0..500_usize {
        deep_var.push('}');
    }
    deep_var.push_str("\n}\n");
    let mut probe = RejectProbe::default();
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from("deep_var_ok.js"),
            ByteSlice::from(deep_var.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    let conflict_var = deep_var.replacen(
        "function deepVars() {\n{",
        "function deepVars() {\n{ let v199 = 0;",
        1,
    );
    let mut conflict_probe = RejectProbe::default();
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut conflict_probe,
            &mut storage,
            NameText::from("deep_var_conflict.js"),
            ByteSlice::from(conflict_var.as_bytes()),
        ),
        Err(WalkError::Rejected)
    );

    let mut deep_fin = String::with_capacity(16_384);
    deep_fin.push_str("function deepFin() {\n");
    for lbl_idx in 0..100_usize {
        writeln!(deep_fin, "l{lbl_idx}: {{").expect("write label");
    }
    for _ in 0..100_usize {
        deep_fin.push_str("try {");
    }
    deep_fin.push_str("break l0;");
    for _ in 0..100_usize {
        deep_fin.push_str("} finally {}");
    }
    deep_fin.push_str("deadInner();");
    for _ in 0..100_usize {
        deep_fin.push('}');
    }
    deep_fin.push_str("\nliveOuter();\n}\n");
    assert_eq!(
        collect_call_reach("deep_labels_finally.js", &deep_fin),
        vec![
            (String::from("deadInner"), 0),
            (String::from("liveOuter"), 1),
        ]
    );

    let mut deep_reach = String::with_capacity(8_192);
    deep_reach.push_str("function nestedReach() {\nreturn;\n");
    for _ in 0..120_usize {
        deep_reach.push_str("(() => { return; ");
    }
    deep_reach.push_str("deepDead();");
    for _ in 0..120_usize {
        deep_reach.push_str(" })();");
    }
    deep_reach.push_str("\n}\n");
    let mut all_nodes = AllNodesReachConsumer {
        total_nodes: 0,
        dead_expr_stmts: 0,
        dead_idents: 0,
        live_returns: 0,
    };
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut all_nodes,
            &mut storage,
            NameText::from("deep_nested_reach.js"),
            ByteSlice::from(deep_reach.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );
    assert_eq!(all_nodes.live_returns, 121);
    assert!(all_nodes.dead_expr_stmts >= 121);
    assert_eq!(
        collect_call_reach("deep_nested_reach_check.js", &deep_reach),
        vec![(String::from("deepDead"), 0)]
    );
    Ok("r3_07_ok")
}

/// Round 4 (R2) early-syntax, reachability, reentrancy, and linear-scaling cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("r2_06_duplicate_lexical_redeclarations_rejected_and_valid_ts_accepted"),
        word: Word::Succeeds,
        input: || run_r2_06_duplicate_lexical_redeclarations,
        expect: Expect::Value("r2_06_ok"),
    },
    Case {
        name: CaseName("r2_07_abrupt_finally_override_reachability"),
        word: Word::Succeeds,
        input: || run_r2_07_abrupt_finally,
        expect: Expect::Value("r2_07_finally_ok"),
    },
    Case {
        name: CaseName("r2_07_jsx_callback_reachability"),
        word: Word::Succeeds,
        input: || run_r2_07_jsx_callbacks,
        expect: Expect::Value("r2_07_jsx_ok"),
    },
    Case {
        name: CaseName("r2_16_reachability_scales_without_quadratic_blowup_on_5000_statements"),
        word: Word::Succeeds,
        input: || run_r2_16_reachability_5000,
        expect: Expect::Value("r2_16_ok"),
    },
    Case {
        name: CaseName("r2_18_with_fact_bytes_reentrant_calls_never_panic"),
        word: Word::Succeeds,
        input: || run_r2_18_reentrant_bytes,
        expect: Expect::Value("r2_18_ok"),
    },
    Case {
        name: CaseName("r3_08_binding_pattern_defaults_and_computed_keys_checked"),
        word: Word::Succeeds,
        input: || run_r3_08_binding_defaults_and_keys,
        expect: Expect::Value("r3_08_defaults_ok"),
    },
    Case {
        name: CaseName("r3_08_chained_loop_labels_and_nested_finally_override_reachability"),
        word: Word::Succeeds,
        input: || run_r3_08_chained_labels,
        expect: Expect::Value("r3_08_labels_ok"),
    },
    Case {
        name: CaseName(
            "r3_07_and_r2_16_linear_scaling_for_deep_var_hoisting_finally_and_nested_reach",
        ),
        word: Word::Succeeds,
        input: || run_r3_07_linear_scaling,
        expect: Expect::Value("r3_07_ok"),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| input());
}
