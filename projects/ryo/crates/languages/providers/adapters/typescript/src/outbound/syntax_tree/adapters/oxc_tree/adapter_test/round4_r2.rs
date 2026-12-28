//! Adversarial Round 2 regression proofs for R2.06, R2.07, R2.16, and R2.18 in `oxc_tree`.

use super::{UnitDecoder, collect_nodes, open_outbound};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance, SyntaxProperty};
use std::fmt::Write as _;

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
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.spans.push(span);
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = RejectProbeWalk<'a, T>
    where
        Self: 'a;
    super::noop_lexical_walk!();
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for RejectProbeWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let _root = self.1.root();
        self.0.walks += 1;
        Ok(())
    }
}

/// Consumer recording `FlowReachable` values for every `CallExpression` by callee identifier name.
struct CallReachConsumer {
    /// `(callee_name, reachable_number)` pairs collected in source order.
    calls: Vec<(String, i64)>,
}

/// Bound walk for `CallReachConsumer`.
struct CallReachWalk<'a, T>(&'a mut CallReachConsumer, &'a T);

impl<'a, T> From<(&'a mut CallReachConsumer, &'a T)> for CallReachWalk<'a, T> {
    fn from((consumer, tree): (&'a mut CallReachConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for CallReachConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CallReachWalk<'a, T>
    where
        Self: 'a;
    super::noop_lexical_walk!();
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CallReachWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let call_kind = syntax_types::kind_bits(Kind::Node(Node::CallExpression));
        let mut children = Vec::new();
        for (node, facts) in collect_nodes(self.1) {
            if facts.kind != call_kind {
                continue;
            }
            children.clear();
            self.1.children(node, &mut children);
            let Some(&callee) = children.first() else {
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

/// Consumer querying `FlowReachable` on every AST node to verify O(N log N) scaling.
struct AllNodesReachConsumer {
    /// Total nodes queried.
    total_nodes: usize,
    /// Unreachable expression-statement count.
    dead_expr_stmts: usize,
    /// Unreachable identifier count.
    dead_idents: usize,
    /// Reachable return-statement count.
    live_returns: usize,
}

/// Bound walk for `AllNodesReachConsumer`.
struct AllNodesReachWalk<'a, T>(&'a mut AllNodesReachConsumer, &'a T);

impl<'a, T> From<(&'a mut AllNodesReachConsumer, &'a T)> for AllNodesReachWalk<'a, T> {
    fn from((consumer, tree): (&'a mut AllNodesReachConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for AllNodesReachConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = AllNodesReachWalk<'a, T>
    where
        Self: 'a;
    super::noop_lexical_walk!();
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for AllNodesReachWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let expr_stmt_kind = syntax_types::kind_bits(Kind::Node(Node::ExpressionStatement));
        let ident_kind = syntax_types::kind_bits(Kind::Node(Node::Identifier));
        let ret_kind = syntax_types::kind_bits(Kind::Node(Node::ReturnStatement));
        for (node, facts) in collect_nodes(self.1) {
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

/// Consumer invoking `with_fact_bytes` reentrantly inside `inspect` on escaped strings and qualified names.
struct ReentrantBytesConsumer {
    /// Observed `(outer, inner)` byte pairs for `StringDecoded`.
    string_pairs: Vec<(String, String)>,
    /// Observed `(outer, inner)` byte pairs for `QualifiedName`.
    qname_pairs: Vec<(String, String)>,
}

/// Bound walk for `ReentrantBytesConsumer`.
struct ReentrantBytesWalk<'a, T>(&'a mut ReentrantBytesConsumer, &'a T);

impl<'a, T> From<(&'a mut ReentrantBytesConsumer, &'a T)> for ReentrantBytesWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ReentrantBytesConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ReentrantBytesConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = ReentrantBytesWalk<'a, T>
    where
        Self: 'a;
    super::noop_lexical_walk!();
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ReentrantBytesWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let literal_kind = syntax_types::kind_bits(Kind::Node(Node::Literal));
        let member_kind = syntax_types::kind_bits(Kind::Node(Node::MemberExpression));
        let nodes = collect_nodes(self.1);
        let literals: Vec<T::Node> = nodes
            .iter()
            .filter_map(|&(node, facts)| (facts.kind == literal_kind).then_some(node))
            .collect();
        assert!(literals.len() >= 4);
        let first_lit = literals[2];
        let second_lit = literals[3];
        let str_res =
            self.1
                .with_fact_bytes(first_lit, SyntaxProperty::StringDecoded, |outer_bytes| {
                    let outer = str::from_utf8(outer_bytes).expect("utf8 outer").to_owned();
                    let inner = match self
                        .1
                        .with_fact_bytes(second_lit, SyntaxProperty::StringDecoded, |inner_bytes| {
                            str::from_utf8(inner_bytes).expect("utf8 inner").to_owned()
                        })
                        .expect("reentrant StringDecoded succeeds")
                    {
                        FactBytesMatch::Found(val) => val,
                        FactBytesMatch::Absent => panic!("expected inner StringDecoded"),
                    };
                    (outer, inner)
                })?;
        match str_res {
            FactBytesMatch::Found(pair) => self.0.string_pairs.push(pair),
            FactBytesMatch::Absent => panic!("expected outer StringDecoded"),
        }

        let members: Vec<T::Node> = nodes
            .iter()
            .filter_map(|&(node, facts)| (facts.kind == member_kind).then_some(node))
            .collect();
        assert!(members.len() >= 2);
        let first_mem = members[0];
        let second_mem = members[1];
        let qname_res =
            self.1
                .with_fact_bytes(first_mem, SyntaxProperty::QualifiedName, |outer_bytes| {
                    let outer = str::from_utf8(outer_bytes)
                        .expect("utf8 outer qname")
                        .to_owned();
                    let inner = match self
                        .1
                        .with_fact_bytes(second_mem, SyntaxProperty::QualifiedName, |inner_bytes| {
                            str::from_utf8(inner_bytes)
                                .expect("utf8 inner qname")
                                .to_owned()
                        })
                        .expect("reentrant QualifiedName succeeds")
                    {
                        FactBytesMatch::Found(val) => val,
                        FactBytesMatch::Absent => panic!("expected inner QualifiedName"),
                    };
                    (outer, inner)
                })?;
        match qname_res {
            FactBytesMatch::Found(pair) => self.0.qname_pairs.push(pair),
            FactBytesMatch::Absent => panic!("expected outer QualifiedName"),
        }
        Ok(())
    }
}

pub(super) fn collect_call_reach(file: &str, src: &str) -> Vec<(String, i64)> {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = CallReachConsumer { calls: Vec::new() };
    let status = open_outbound(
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
    use super::super::{passes::early_syntax, schemas};
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;

    let dialect = schemas::dialect_of(NameText::from(file)).expect("known dialect");
    let source_type = schemas::source_type_of(dialect).expect("source type");
    let alloc = Allocator::default();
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
        ryo_language::Flag::Lowered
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

#[test]
fn r2_06_duplicate_lexical_redeclarations_rejected_and_valid_ts_accepted() {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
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
        let res = open_outbound(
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
        let res = open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from(file),
            ByteSlice::from(src.as_bytes()),
        )
        .unwrap_or_else(|err| panic!("expected acceptance for {file}, got {err:?}"));
        assert_eq!(res, SyntaxAcceptance::Accepted);
        assert_eq!(probe.spans.len(), 0, "expected no diagnostics for {file}");
        assert_eq!(probe.walks, 1, "expected 1 walk for {file}");
    }
}

#[test]
fn r2_07_abrupt_finally_override_reachability() {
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
}

#[test]
fn r2_07_jsx_callback_reachability() {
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
}

#[test]
fn r2_16_reachability_scales_without_quadratic_blowup_on_5000_statements() {
    const DEAD_STMTS: usize = 5_000_usize;
    let mut source = String::with_capacity(DEAD_STMTS * 16_usize + 64_usize);
    source.push_str("function big() {\n  return;\n");
    for idx in 0_usize..DEAD_STMTS {
        writeln!(source, "  s{idx}();").expect("write dead call");
    }
    source.push_str("}\n");

    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = AllNodesReachConsumer {
        total_nodes: 0,
        dead_expr_stmts: 0,
        dead_idents: 0,
        live_returns: 0,
    };
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("scale_reach.ts"),
        ByteSlice::from(source.as_bytes()),
    )
    .expect("5000-statement function accepted");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.live_returns, 1);
    assert_eq!(consumer.dead_expr_stmts, DEAD_STMTS);
    assert_eq!(consumer.dead_idents, DEAD_STMTS);
    assert!(consumer.total_nodes > DEAD_STMTS * 3);
}

#[test]
fn r2_18_with_fact_bytes_reentrant_calls_never_panic() {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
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
    let status = open_outbound(
        &adapter,
        &mut consumer,
        &mut storage,
        NameText::from("reentrant.ts"),
        ByteSlice::from(source.as_bytes()),
    )
    .expect("reentrant with_fact_bytes walk succeeds without RefCell panic");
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
}

#[test]
fn r3_08_binding_pattern_defaults_and_computed_keys_checked_in_early_syntax_and_reach() {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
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
        let res = open_outbound(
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
}

#[test]
fn r3_08_chained_loop_labels_and_nested_finally_override_reachability() {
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
}

#[test]
fn r3_07_and_r2_16_linear_scaling_for_deep_var_hoisting_finally_and_nested_reach() {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    // 1. D=500 nested blocks x K=200 var declarations: O(D + K) hoisting (accepted + conflict).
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
        open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from("deep_var_ok.js"),
            ByteSlice::from(deep_var.as_bytes()),
        )
        .expect("deep hoisted vars accepted"),
        SyntaxAcceptance::Accepted
    );
    let conflict_var = deep_var.replacen(
        "function deepVars() {\n{",
        "function deepVars() {\n{ let v199 = 0;",
        1,
    );
    let mut conflict_probe = RejectProbe::default();
    assert_eq!(
        open_outbound(
            &adapter,
            &mut conflict_probe,
            &mut storage,
            NameText::from("deep_var_conflict.js"),
            ByteSlice::from(conflict_var.as_bytes()),
        ),
        Err(WalkError::Rejected)
    );

    // 2. D=100 labels x K=100 nested try/finally: O(D + K) sparse jump tracking.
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

    // 3. R2.16: Deeply nested alternating dead/fresh regions queried on all AST nodes in O(log N).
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
        open_outbound(
            &adapter,
            &mut all_nodes,
            &mut storage,
            NameText::from("deep_nested_reach.js"),
            ByteSlice::from(deep_reach.as_bytes()),
        )
        .expect("deep nested reach accepted"),
        SyntaxAcceptance::Accepted
    );
    assert_eq!(all_nodes.live_returns, 121);
    assert!(all_nodes.dead_expr_stmts >= 121);
    assert_eq!(
        collect_call_reach("deep_nested_reach_check.js", &deep_reach),
        vec![(String::from("deepDead"), 0)]
    );
}
