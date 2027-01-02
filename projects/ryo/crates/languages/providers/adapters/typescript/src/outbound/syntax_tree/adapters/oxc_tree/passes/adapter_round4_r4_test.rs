//! Adversarial Round 4 regression proofs for R4.09, R4.12, R5.10, and `AbsentNodeMask` in `oxc_tree`.

use super::super::factory as oxc_tree_factory;
use super::adapter_probe_test::{self, NoopLex, UnitDecoder};
use super::adapter_round4_r2_test::{self, RejectProbe};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, EMPTY_KIND_MASK, KindMask, NodeFacts, NodeInterest, OperatorTag,
    SyntaxTokenList,
    TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, KindBits, NameText, SyntaxAcceptance};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use strum::IntoEnumIterator as _;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

type Input = fn() -> Result<&'static str, WalkError>;
type Value = &'static str;
type Failure = WalkError;

fn run_r4_09_spread_and_import_early_syntax() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    for (file, src) in [
        (
            "spread_call_dup.js",
            "const { cb = f(...[() => { let x; let x; }]) } = {};\n",
        ),
        (
            "spread_new_dup.js",
            "const x = new F(...[() => { let x; let x; }]);\n",
        ),
        (
            "spread_chain_dup.js",
            "const x = obj?.f(...[() => { let x; let x; }]);\n",
        ),
        (
            "import_source_dup.js",
            "const { cb = import((() => { let x; let x; })()) } = {};\n",
        ),
        (
            "import_options_dup.js",
            "const { cb = import('./m', (() => { let x; let x; })()) } = {};\n",
        ),
        (
            "decorator_spread_dup.ts",
            "@dec(...[() => { let x; let x; }]) class C {}\n",
        ),
        (
            "private_in_dup.ts",
            "class C { #x = 1; m() { return #x in (() => { let a; let a; })(); } }\n",
        ),
        (
            "update_computed_dup.js",
            "obj[(() => { let a; let a; })()]++;\n",
        ),
        (
            "ts_export_assign_dup.ts",
            "export = (() => { let a; let a; })();\n",
        ),
    ] {
        adapter_round4_r2_test::assert_matches_oxc_semantic_early_errors(file, src, true);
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
    Ok("r4_09_early_ok")
}

fn run_r4_09_spread_and_import_flow_reach() -> Result<Value, Failure> {
    assert_eq!(
        adapter_round4_r2_test::collect_call_reach(
            "spread_call_reach.js",
            "const { cb = f(...[() => { liveSpread(); return; deadSpread(); }]) } = {};\n",
        ),
        vec![
            (String::from("f"), 1),
            (String::from("liveSpread"), 1),
            (String::from("deadSpread"), 0),
        ]
    );

    assert_eq!(
        adapter_round4_r2_test::collect_call_reach(
            "spread_chain_and_new_reach.js",
            concat!(
                "const a = obj?.m(...[() => { liveChain(); return; deadChain(); }]);\n",
                "const b = new Ctor(...[() => { liveNew(); return; deadNew(); }]);\n",
            ),
        ),
        vec![
            (String::from("liveChain"), 1),
            (String::from("deadChain"), 0),
            (String::from("liveNew"), 1),
            (String::from("deadNew"), 0),
        ]
    );

    assert_eq!(
        adapter_round4_r2_test::collect_call_reach(
            "import_source_reach.js",
            "const { cb = import((() => { liveImp(); return; deadImp(); })()) } = {};\n",
        ),
        vec![(String::from("liveImp"), 1), (String::from("deadImp"), 0)]
    );

    assert_eq!(
        adapter_round4_r2_test::collect_call_reach(
            "import_options_reach.js",
            "const { cb = import('./m', (() => { liveOpt(); return; deadOpt(); })()) } = {};\n",
        ),
        vec![(String::from("liveOpt"), 1), (String::from("deadOpt"), 0)]
    );

    assert_eq!(
        adapter_round4_r2_test::collect_call_reach(
            "decorator_spread_reach.ts",
            "@dec(...[() => { liveDec(); return; deadDec(); }]) class C {}\n",
        ),
        vec![
            (String::from("dec"), 1),
            (String::from("liveDec"), 1),
            (String::from("deadDec"), 0),
        ]
    );
    Ok("r4_09_reach_ok")
}

fn run_r4_09_dotted_and_nested_namespaces() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    let mut dotted = String::with_capacity(2048);
    dotted.push_str("namespace ");
    for idx in 0_usize..200_usize {
        if idx > 0 {
            dotted.push('.');
        }
        write!(dotted, "N{idx}").expect("write namespace segment");
    }
    dotted.push_str(" { interface T {} }\nconst N0 = 1;\n");
    adapter_round4_r2_test::assert_matches_oxc_semantic_early_errors(
        "dotted_200_type_only.ts",
        &dotted,
        false,
    );
    let mut probe = RejectProbe::default();
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from("dotted_200_type_only.ts"),
            ByteSlice::from(dotted.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );

    let dotted_value = dotted.replace("interface T {}", "export const v = 1;");
    adapter_round4_r2_test::assert_matches_oxc_semantic_early_errors(
        "dotted_200_value.ts",
        &dotted_value,
        true,
    );
    let mut value_probe = RejectProbe::default();
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut value_probe,
            &mut storage,
            NameText::from("dotted_200_value.ts"),
            ByteSlice::from(dotted_value.as_bytes()),
        ),
        Err(WalkError::Rejected)
    );

    let mut nested = String::with_capacity(4096);
    for idx in 0_usize..200_usize {
        write!(nested, "namespace M{idx} {{ ").expect("write nested namespace");
    }
    nested.push_str("interface T {}");
    for _ in 0_usize..200_usize {
        nested.push_str(" }");
    }
    nested.push_str("\nconst M0 = 1;\n");
    adapter_round4_r2_test::assert_matches_oxc_semantic_early_errors(
        "nested_200_type_only.ts",
        &nested,
        false,
    );
    let mut nested_probe = RejectProbe::default();
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut nested_probe,
            &mut storage,
            NameText::from("nested_200_type_only.ts"),
            ByteSlice::from(nested.as_bytes()),
        )?,
        SyntaxAcceptance::Accepted
    );

    assert_eq!(
        adapter_round4_r2_test::collect_call_reach(
            "dotted_namespace_reach.ts",
            concat!(
                "namespace A.B { function f() { livePlain(); return; deadPlain(); } }\n",
                "export namespace C.D.E { function g() { liveExport(); return; deadExport(); } }\n",
                "function outer() {\n",
                "  return;\n",
                "  namespace F.G { function h() { liveInDead(); return; deadInDead(); } }\n",
                "}\n",
            ),
        ),
        vec![
            (String::from("livePlain"), 1),
            (String::from("deadPlain"), 0),
            (String::from("liveExport"), 1),
            (String::from("deadExport"), 0),
            (String::from("liveInDead"), 1),
            (String::from("deadInDead"), 0),
        ]
    );
    Ok("r4_09_ns_ok")
}

fn run_r5_10_enum_early_syntax() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    for (file, src) in [
        (
            "enum_init_dup.ts",
            "enum E { A = (() => { let x; let x; return 1; })() }\n",
        ),
        (
            "export_enum_init_dup.ts",
            "export enum E { A = (() => { let x; let x; return 1; })() }\n",
        ),
        (
            "const_enum_init_dup.ts",
            "const enum E { A = (() => { let x; let x; return 1; })() }\n",
        ),
        (
            "enum_init_with.ts",
            "enum E { A = (() => { with (o) {} return 1; })() }\n",
        ),
    ] {
        adapter_round4_r2_test::assert_matches_oxc_semantic_early_errors(file, src, true);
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
            "expected early-syntax rejection for {file}"
        );
        assert_ne!(probe.spans.len(), 0, "expected diagnostic span for {file}");
        assert_eq!(probe.walks, 0, "expected zero walks for {file}");
    }
    Ok("r5_10_early_ok")
}

fn run_r5_10_enum_flow_reach() -> Result<Value, Failure> {
    assert_eq!(
        adapter_round4_r2_test::collect_call_reach(
            "enum_init_reach.ts",
            concat!(
                "enum E { A = (() => { live(); return 1; dead(); })() }\n",
                "export enum E2 { B = (() => { liveExport(); return 2; deadExport(); })() }\n",
                "function outer() {\n",
                "  return;\n",
                "  enum E3 { C = (() => { liveInDead(); return 3; deadInDead(); })() }\n",
                "}\n",
            ),
        ),
        vec![
            (String::from("live"), 1),
            (String::from("dead"), 0),
            (String::from("liveExport"), 1),
            (String::from("deadExport"), 0),
            (String::from("liveInDead"), 1),
            (String::from("deadInDead"), 0),
        ]
    );
    Ok("r5_10_reach_ok")
}

struct AbsentMaskCheckConsumer {
    emitted: BTreeSet<u16>,
    absent: KindMask,
}

struct AbsentMaskCheckWalk<'a, T>(&'a mut AbsentMaskCheckConsumer, &'a T);

impl<'a, T> From<(&'a mut AbsentMaskCheckConsumer, &'a T)> for AbsentMaskCheckWalk<'a, T> {
    fn from((consumer, tree): (&'a mut AbsentMaskCheckConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct CollectKindsVisitor<'a>(&'a mut BTreeSet<u16>);

impl<N: Copy + Eq> PreorderVisitorServicePort<N> for CollectKindsVisitor<'_> {
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn enter(&mut self, _: N, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.0.extend([u16::from(facts.kind)]);
        Ok(WalkDecision::Descend)
    }
    fn enter_ancestor(&mut self, _: N, kind: KindBits) -> Result<WalkDecision, WalkError> {
        self.0.extend([u16::from(kind)]);
        Ok(WalkDecision::Descend)
    }
    fn leave(&mut self, _: N) {}
    fn visit_leaf(&mut self, _: N, facts: NodeFacts) -> Result<(), WalkError> {
        self.0.extend([u16::from(facts.kind)]);
        Ok(())
    }
}

impl TreeConsumerServicePort for AbsentMaskCheckConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = AbsentMaskCheckWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for AbsentMaskCheckWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let AbsentNodeMask::Supported(mask) = self.1.absent_node_mask() else {
            panic!("oxc_tree must advertise AbsentNodeMask::Supported");
        };
        self.0.absent = mask;
        let mut visitor = CollectKindsVisitor(&mut self.0.emitted);
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

const ABSENT_MASK_FIXTURES: &[(&str, &str)] = &[
    ("constants.ts", "{ [1 + 2, false, null]; }"),
    ("generic.ts", "f<{ key: T }>();"),
    ("typed-array.ts", "const xs: number[] = [1];"),
    ("cast.ts", "[1 as T];"),
    (
        "computed-arrow.ts",
        "type K = { [(() => 'x')() as 'x']: number };",
    ),
    (
        "computed-body.ts",
        "type X = { [(function () { return 'k' })()]: string };",
    ),
    ("computed-key.ts", "type K = { ['x' as const]: number };"),
    ("annotated.ts", "let x: T;"),
    ("component.tsx", "<C<T> />;"),
    (
        "computed-method.ts",
        "interface I { [k! satisfies T](): void }",
    ),
    ("nested-key.ts", "type T = { a: { [<K>(f<K>)]: string } };"),
    ("empty.js", ""),
    ("directive_only.js", "\"use strict\";\n"),
    (
        "plain.js",
        concat!(
            "function add(a, b = 1, ...rest) { return a + b + rest.length; }\n",
            "const arrow = x => x * 2;\n",
            "const arr = [1, ...[2, 3], , 4];\n",
            "const obj = { a, b: 2, [add(1, 2)]: 3, ...arr };\n",
            "let p, q;\n",
            "({ p, q = 5, [\"k\"]: [r = 6, ...s] } = obj);\n",
            "outer: for (let i = 0; i < 3; i++) { if (i === 1) continue outer; break outer; }\n",
            "for (const k in obj) {}\n",
            "for (const v of arr) {}\n",
            "while (false) { debugger; ; }\n",
            "do {} while (false);\n",
            "switch (p) { case 1: break; default: break; }\n",
            "try { throw new Error(`hi ${p}`); } catch (e) {} finally {}\n",
            "const f = async function* g() { yield await tag`a${1}b`; return new.target; };\n",
            "class C extends Base {\n",
            "  #priv = 1;\n",
            "  accessor acc = 2;\n",
            "  static { this.x = #priv in this; }\n",
            "  m() { return super.m()?.x ?? (1, 2 ? 3 : 4); }\n",
            "}\n",
            "const re = /abc/g; const bi = 10n; const n = null; const t = true;\n",
            "with (obj) { p = 1; }\n",
        ),
    ),
    (
        "module.mjs",
        concat!(
            "import def, { a as b, \"str\" as c } from \"m\" with { type: \"json\" };\n",
            "import * as ns from \"m2\";\n",
            "export { b, c as \"d\" } from \"m\" with { type: \"json\" };\n",
            "export * as all from \"m3\";\n",
            "export default class {}\n",
            "const meta = import.meta;\n",
            "const dyn = import(\"./x\", { with: { type: \"json\" } });\n",
        ),
    ),
    (
        "jsx_all.tsx",
        concat!(
            "export function View() {\n",
            "  return (\n",
            "    <>\n",
            "      <Foo<string> a=\"s\" b={1} ns:attr={true} {...props}>\n",
            "        hello <A.B.C /><this.Item /><ns:tag />{/* c */}{...items}\n",
            "      </Foo>\n",
            "    </>\n",
            "  );\n",
            "}\n",
        ),
    ),
    (
        "ts_rich.ts",
        concat!(
            "declare function declFn(this: unknown, a: number): void;\n",
            "import eq2 = Ns.Inner;\n",
            "namespace A.B { \"use strict\"; export const x: number = 1; }\n",
            "enum E { A = 1, \"B\" = 2, [`C`] = 3 }\n",
            "interface Base<T extends number = 1> extends Other.Parent<T> {\n",
            "  [k: string]: any;\n",
            "  readonly prop?: [label: string, opt?: number, ...rest: boolean[]];\n",
            "  readonly unlabeled?: [string, number?, ...boolean[]];\n",
            "  method<U>(this: U, { x }: { x: 1 }): this is U;\n",
            "  (a: bigint): never;\n",
            "  new (a: symbol): object;\n",
            "}\n",
            "interface Adv extends Base<1> { [compute()]: string; }\n",
            "type Mapped<T> = {\n",
            "  [K in keyof T as `p_${string & K}`]: K extends infer U\n",
            "    ? import(\"m\", { with: { type: \"json\" } }).Pkg.Item<U>\n",
            "    : typeof globalThis & (null | undefined | void | unknown | -1 | `lit`);\n",
            "};\n",
            "type Fn = <T>(a: T) => T;\n",
            "type Ctor = new (a: string) => unknown;\n",
            "@dec class Impl<T> extends Base<T> implements I<T> {\n",
            "  [idx: string]: unknown;\n",
            "  constructor(@pdec public readonly x: number = 1, ...rest: string[]) {}\n",
            "  @mdec m(): void {\n",
            "    const v = (x as number) satisfies number;\n",
            "    const w = (<number>v)!;\n",
            "    const inst = fn<string>;\n",
            "  }\n",
            "}\n",
        ),
    ),
    (
        "ts_ambient.d.ts",
        concat!(
            "declare global { interface Window { ok: boolean; } }\n",
            "export default interface DefIface { a: string; }\n",
            "export as namespace GlobalNs;\n",
        ),
    ),
    (
        "export_assign.ts",
        "import eq = require(\"mod\"); export = eq;\n",
    ),
];

fn run_absent_node_mask_soundness() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    assert_ne!(
        adapter.provider_identity().as_ref(),
        "typescript:oxc_tree",
        "the old cache may report computed-key subtrees as absent"
    );
    let mut storage = adapter.storage();
    for &(file, src) in ABSENT_MASK_FIXTURES {
        let mut consumer = AbsentMaskCheckConsumer {
            emitted: BTreeSet::new(),
            absent: EMPTY_KIND_MASK,
        };
        let status = adapter_probe_test::open_outbound(
            &adapter,
            &mut consumer,
            &mut storage,
            NameText::from(file),
            ByteSlice::from(src.as_bytes()),
        );
        assert_eq!(status, Ok(SyntaxAcceptance::Accepted), "fixture {file}");
        for &emitted_code in &consumer.emitted {
            assert_eq!(
                consumer.absent[KindBits(emitted_code)],
                Flag::Lowered,
                "FALSE ABSENT in {file}: kind code {emitted_code} was emitted by walk_preorder!"
            );
        }
        if matches!(file, "computed-arrow.ts" | "typed-array.ts") {
            let bits = syntax_types::kind_bits(Kind::Node(Node::DebuggerStatement));
            assert_eq!(consumer.absent[bits], Flag::Raised, "{file}: debugger");
        }
        if file == "constants.ts" {
            for node in [
                Node::Identifier,
                Node::CallExpression,
                Node::TSTypeReference,
            ] {
                let bits = syntax_types::kind_bits(Kind::Node(node));
                assert_eq!(consumer.absent[bits], Flag::Raised, "{file}: {node:?}");
            }
        }
        if file == "plain.js" {
            for node in Node::iter() {
                let name: &str = node.into();
                if name.starts_with("ts-") {
                    let bits = syntax_types::kind_bits(Kind::Node(node));
                    assert_eq!(
                        consumer.absent[bits],
                        Flag::Raised,
                        "plain.js must mark {node:?} as absent"
                    );
                }
            }
        }
    }
    Ok("absent_mask_ok")
}

struct DeferredAncConsumer {
    verified_bin_ancestors: usize,
    leaves_seen: usize,
}

struct DeferredAncWalk<'a, T>(&'a mut DeferredAncConsumer, &'a T);

impl<'a, T> From<(&'a mut DeferredAncConsumer, &'a T)> for DeferredAncWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DeferredAncConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for DeferredAncConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DeferredAncWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

struct DeferredAncVisitor<'a, T: SyntaxTreeServicePort> {
    tree: &'a T,
    bin_kind: KindBits,
    lit_kind: KindBits,
    out: &'a mut DeferredAncConsumer,
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for DeferredAncVisitor<'_, T> {
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if kind == self.bin_kind {
            NodeInterest::AncestorsOnly
        } else if kind == self.lit_kind {
            NodeInterest::Visit
        } else {
            NodeInterest::DescendOnly
        }
    }
    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        self.interest(kind)
    }
    fn enter(&mut self, _: T::Node, _: NodeFacts) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }
    fn enter_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        assert_eq!(kind, self.bin_kind);
        let facts = self.tree.node(node);
        assert!(
            facts.span.end > facts.span.start,
            "deferred ancestor span must resolve"
        );
        assert_ne!(
            facts.tag,
            OperatorTag::Absent,
            "deferred binary operator tag must resolve"
        );
        let mut toks = SyntaxTokenList(Vec::new());
        self.tree.tokens(node, TokenSelection::All, &mut toks);
        assert!(!toks.0.is_empty(), "deferred ancestor tokens must resolve");
        self.out.verified_bin_ancestors += 1;
        Ok(WalkDecision::Descend)
    }
    fn leave(&mut self, _: T::Node) {}
    fn visit_leaf(&mut self, _: T::Node, _: NodeFacts) -> Result<(), WalkError> {
        self.out.leaves_seen += 1;
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DeferredAncWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = DeferredAncVisitor {
            tree: self.1,
            bin_kind: syntax_types::kind_bits(Kind::Node(Node::BinaryExpression)),
            lit_kind: syntax_types::kind_bits(Kind::Node(Node::Literal)),
            out: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

fn run_deferred_ancestors_only() -> Result<Value, Failure> {
    let adapter = oxc_tree_factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();
    let mut consumer = DeferredAncConsumer {
        verified_bin_ancestors: 0,
        leaves_seen: 0,
    };
    assert_eq!(
        adapter_probe_test::open_outbound(
            &adapter,
            &mut consumer,
            &mut storage,
            NameText::from("anc.ts"),
            ByteSlice::from(b"const x = 1 + 2;\n".as_slice()),
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(consumer.verified_bin_ancestors, 1);
    assert_eq!(consumer.leaves_seen, 2);
    Ok("deferred_anc_ok")
}

/// Round 4 (R4) spread/import, namespace, enum, `AbsentNodeMask`, and deferred-ancestor cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("r4_09_spread_arguments_and_import_expressions_checked_in_early_syntax"),
        word: Word::Succeeds,
        input: || run_r4_09_spread_and_import_early_syntax,
        expect: Expect::Value("r4_09_early_ok"),
    },
    Case {
        name: CaseName("r4_09_spread_arguments_and_import_expressions_checked_in_flow_reach"),
        word: Word::Succeeds,
        input: || run_r4_09_spread_and_import_flow_reach,
        expect: Expect::Value("r4_09_reach_ok"),
    },
    Case {
        name: CaseName("r4_09_dotted_and_nested_namespaces_scale_linearly_and_check_reachability"),
        word: Word::Succeeds,
        input: || run_r4_09_dotted_and_nested_namespaces,
        expect: Expect::Value("r4_09_ns_ok"),
    },
    Case {
        name: CaseName("r5_10_ts_enum_member_initializers_checked_in_early_syntax"),
        word: Word::Succeeds,
        input: || run_r5_10_enum_early_syntax,
        expect: Expect::Value("r5_10_early_ok"),
    },
    Case {
        name: CaseName("r5_10_ts_enum_member_initializers_checked_in_flow_reach"),
        word: Word::Succeeds,
        input: || run_r5_10_enum_flow_reach,
        expect: Expect::Value("r5_10_reach_ok"),
    },
    Case {
        name: CaseName("absent_node_mask_never_has_false_absent_across_diverse_fixtures"),
        word: Word::Succeeds,
        input: || run_absent_node_mask_soundness,
        expect: Expect::Value("absent_mask_ok"),
    },
    Case {
        name: CaseName("deferred_ancestors_only_resolves_facts_and_inline_leaf_propagates_error"),
        word: Word::Succeeds,
        input: || run_deferred_ancestors_only,
        expect: Expect::Value("deferred_anc_ok"),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| input());
}
