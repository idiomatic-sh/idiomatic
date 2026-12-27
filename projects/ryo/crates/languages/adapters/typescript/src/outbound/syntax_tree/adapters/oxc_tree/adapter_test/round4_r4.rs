//! Adversarial Round 4 regression proofs for R4.09 and R4.12 in `oxc_tree`.

use super::round4_r2::{RejectProbe, assert_matches_oxc_semantic_early_errors, collect_call_reach};
use super::{UnitDecoder, open_outbound};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{NameText, SyntaxAcceptance};
use std::fmt::Write as _;

#[test]
fn r4_09_spread_arguments_and_import_expressions_checked_in_early_syntax() {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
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
}

#[test]
fn r4_09_spread_arguments_and_import_expressions_checked_in_flow_reach() {
    assert_eq!(
        collect_call_reach(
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
        collect_call_reach(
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
        collect_call_reach(
            "import_source_reach.js",
            "const { cb = import((() => { liveImp(); return; deadImp(); })()) } = {};\n",
        ),
        vec![(String::from("liveImp"), 1), (String::from("deadImp"), 0)]
    );

    assert_eq!(
        collect_call_reach(
            "import_options_reach.js",
            "const { cb = import('./m', (() => { liveOpt(); return; deadOpt(); })()) } = {};\n",
        ),
        vec![(String::from("liveOpt"), 1), (String::from("deadOpt"), 0)]
    );

    assert_eq!(
        collect_call_reach(
            "decorator_spread_reach.ts",
            "@dec(...[() => { liveDec(); return; deadDec(); }]) class C {}\n",
        ),
        vec![
            (String::from("dec"), 1),
            (String::from("liveDec"), 1),
            (String::from("deadDec"), 0),
        ]
    );
}

#[test]
fn r4_09_dotted_and_nested_namespaces_scale_linearly_and_check_reachability() {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
    let mut storage = adapter.storage();

    // 1. Dotted 200-deep interface-only namespace chain: O(D) non-instantiated (merges with `const N0 = 1`).
    let mut dotted = String::with_capacity(2048);
    dotted.push_str("namespace ");
    for idx in 0_usize..200_usize {
        if idx > 0 {
            dotted.push('.');
        }
        write!(dotted, "N{idx}").expect("write namespace segment");
    }
    dotted.push_str(" { interface T {} }\nconst N0 = 1;\n");
    assert_matches_oxc_semantic_early_errors("dotted_200_type_only.ts", &dotted, false);
    let mut probe = RejectProbe::default();
    assert_eq!(
        open_outbound(
            &adapter,
            &mut probe,
            &mut storage,
            NameText::from("dotted_200_type_only.ts"),
            ByteSlice::from(dotted.as_bytes()),
        )
        .expect("200-deep interface-only dotted namespace accepted"),
        SyntaxAcceptance::Accepted
    );

    // 2. Dotted 200-deep instantiated namespace chain: conflicts with `const N0 = 1`.
    let dotted_value = dotted.replace("interface T {}", "export const v = 1;");
    assert_matches_oxc_semantic_early_errors("dotted_200_value.ts", &dotted_value, true);
    let mut value_probe = RejectProbe::default();
    assert_eq!(
        open_outbound(
            &adapter,
            &mut value_probe,
            &mut storage,
            NameText::from("dotted_200_value.ts"),
            ByteSlice::from(dotted_value.as_bytes()),
        ),
        Err(WalkError::Rejected)
    );

    // 3. Block-nested 200-deep interface-only namespaces: O(D) memoized instantiation check.
    let mut nested = String::with_capacity(4096);
    for idx in 0_usize..200_usize {
        write!(nested, "namespace M{idx} {{ ").expect("write nested namespace");
    }
    nested.push_str("interface T {}");
    for _ in 0_usize..200_usize {
        nested.push_str(" }");
    }
    nested.push_str("\nconst M0 = 1;\n");
    assert_matches_oxc_semantic_early_errors("nested_200_type_only.ts", &nested, false);
    let mut nested_probe = RejectProbe::default();
    assert_eq!(
        open_outbound(
            &adapter,
            &mut nested_probe,
            &mut storage,
            NameText::from("nested_200_type_only.ts"),
            ByteSlice::from(nested.as_bytes()),
        )
        .expect("200-deep block-nested interface-only namespace accepted"),
        SyntaxAcceptance::Accepted
    );

    // 4. Nested dotted `namespace A.B { function f() { return; dead(); } }` reachability (plain, exported, and inside dead code).
    assert_eq!(
        collect_call_reach(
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
}

#[test]
fn r5_10_ts_enum_member_initializers_checked_in_early_syntax() {
    let adapter = super::super::factory::new(QuietKit, UnitDecoder);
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
            "expected early-syntax rejection for {file}"
        );
        assert_ne!(probe.spans.len(), 0, "expected diagnostic span for {file}");
        assert_eq!(probe.walks, 0, "expected zero walks for {file}");
    }
}

#[test]
fn r5_10_ts_enum_member_initializers_checked_in_flow_reach() {
    assert_eq!(
        collect_call_reach(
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
}
