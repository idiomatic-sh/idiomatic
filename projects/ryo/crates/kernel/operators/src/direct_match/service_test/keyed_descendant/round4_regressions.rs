//! Round-4 Codex kernel regression tests for R4.01:
//! - Transitive skipped-producer dependencies under bounded quantifiers (`first`)
//! - Transitive skipped-producer chain targeting `KeyedNested` sibling slot
//! - Nested dynamic text needle under `e.start < a.start` when `n.text = a.text` lies AFTER `a.start`

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_ir::ops::VmOp;
use super::super::super::concepts::vm_ir::schema::DynNeedleTarget;
use super::super::super::errors::DirectCompileError;
use super::super::harness::{DirectTestError, QuietKit, make_leaf_node, make_node, test_caps};
use super::{
    DescTestProvider, F_NAMES, F_TARGETS, K_ALIAS, K_BLOCK, K_DELETE, K_EXPR, K_IMPORT, K_MODULE,
    K_NAME, run_plan, static_name_key,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::{Count, FieldCode};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchPlan, MatchProperty, PatternFault, StructuralTest,
};
use ryo_relations::description::types::{
    FieldWord, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
};
use ryo_ryoql::pattern::types::PatternLibrary;

fn r4_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("module".to_owned())],
        language: LanguageName::from("test".to_owned()),
        kinds: vec![
            KindWord::from("unused".to_owned()),
            KindWord::from("module".to_owned()),
            KindWord::from("import".to_owned()),
            KindWord::from("alias".to_owned()),
            KindWord::from("delete".to_owned()),
            KindWord::from("name".to_owned()),
            KindWord::from("expr".to_owned()),
            KindWord::from("block".to_owned()),
        ],
        fields: vec![
            FieldWord::from(String::new()),
            FieldWord::from("names".to_owned()),
            FieldWord::from("targets".to_owned()),
        ],
        fixed: Vec::new(),
    }
}

fn try_lower_r4_query(query: &str) -> Result<MatchPlan, PatternFault> {
    let vocab = r4_vocab();
    let tokens = ryo_ryoql::query_tokens::factory::new(instrumentation::Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), instrumentation::Off);
    let planner = ryo_plan::factory::new(parser, instrumentation::Off);
    let caps = ProviderCapabilities {
        multi_valued_fields: MultiValuedFields::EMPTY
            .with(FieldCode(F_NAMES))
            .with(FieldCode(F_TARGETS)),
        ..test_caps()
    };
    planner.lower_with_capabilities(query.into(), &vocab, Count(8), caps)
}

fn lower_r4_query(query: &str) -> MatchPlan {
    try_lower_r4_query(query).expect("R4 query lowers cleanly")
}

fn r4_01_first_fixture_provider() -> DescTestProvider {
    DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 22, vec![1, 3]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_BLOCK, 0, 6, 22, vec![4, 5, 6, 7]),
            make_leaf_node(K_EXPR, 0, 7, 9, "e0"),
            make_leaf_node(K_DELETE, 0, 10, 15, "x"),
            make_leaf_node(K_EXPR, 0, 16, 18, "e1"),
            make_leaf_node(K_NAME, 0, 19, 20, "x"),
        ],
        static_names: vec![
            None,
            None,
            Some("x"),
            None,
            None,
            Some("x"),
            None,
            Some("x"),
        ],
    }
}

fn capture_slot_ordinal(mode: CaptureMode) -> usize {
    match mode {
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot.0,
        CaptureMode::Project => 0,
        CaptureMode::Local => panic!("expected captured slot"),
    }
}

#[test]
fn r4_01_transitive_skipped_producer_under_first_preserves_exact_parity()
-> Result<(), DirectTestError> {
    let codex_two_contains = "
        match s: module {
            contains imp: import {
                names: a: alias
            },
            contains block {
                contains b: delete
                    where b.static_name = a.static_name,
                first contains e: expr
                    where e.start > b.start,
                contains n: name
            }
        } where a.static_name = n.static_name;
        emit e;
    ";
    assert!(
        matches!(
            try_lower_r4_query(codex_two_contains),
            Err(PatternFault::Element)
        ),
        "R4.01: two-contains form must refuse unsound KeyedNested inference on `contains block`"
    );

    let query = "
        match a: alias {
            parent import {
                parent module {
                    contains block {
                        contains b: delete
                            where b.static_name = a.static_name,
                        first contains e: expr
                            where e.start > b.start,
                        contains n: name
                    }
                }
            }
        } where a.static_name = n.static_name;
        emit e;
    ";
    let planned = lower_r4_query(query);
    let block_edge = &planned.first.root.edges[0].target.edges[0].target.edges[0];
    assert_eq!(
        block_edge.key,
        EdgeKey::Unkeyed,
        "R4.01: outer contains block must remain Unkeyed when `first` transitively depends on outer-keyed `b`"
    );
    assert!(
        matches!(block_edge.target.edges[0].key, EdgeKey::Equal { .. }),
        "inner `contains b: delete` infers KeyedRoot on outer `a`"
    );

    let mut forced = planned.clone();
    let forced_block = &mut forced.first.root.edges[0].target.edges[0].target.edges[0];
    let n_slot = capture_slot_ordinal(forced_block.target.edges[2].target.capture);
    let a_slot = capture_slot_ordinal(forced.first.root.capture);
    forced_block.key = static_name_key(n_slot, a_slot);
    let comp = compiler::factory::new(QuietKit);
    assert_eq!(
        comp.compile_with_capabilities(&[], test_caps(), &[forced])
            .unwrap_err(),
        DirectCompileError::CyclicEdgeKey,
        "R4.01: vm_analysis must reject forced KeyedNested whose `first` reads a transitively skipped slot `b`"
    );

    let src = b"imp x;{e0;del x;e1;x;}";
    let provider = r4_01_first_fixture_provider();
    let mut unkeyed_control = planned.clone();
    unkeyed_control.first.root.edges[0].target.edges[0]
        .target
        .edges[0]
        .target
        .edges[0]
        .key = EdgeKey::Unkeyed;
    let hits = run_plan(&provider, src, planned)?;
    let control_hits = run_plan(&provider, src, unkeyed_control)?;
    assert_eq!(
        hits,
        vec![(16, 18)],
        "R4.01: must emit `e1` (16..18) when a, b, n all have static_name 'x' and b precedes e1"
    );
    assert_eq!(hits, control_hits);
    Ok(())
}

#[test]
fn r4_01_transitive_skipped_producer_chain_binding_sibling_is_rejected_by_vm_analysis()
-> Result<(), DirectTestError> {
    // Even without `first`: if `b` is keyed on outer `a` (skipped during CollectKeys) and
    // `e` (which binds the KeyedNested sibling `n`) is keyed on `b`, `e` would ALSO be skipped
    // during CollectKeys and lose `n`!
    // Planner MUST NOT key `e` on skipped `b`, and vm_analysis MUST reject forced `CyclicEdgeKey`.
    let query = "
        match a: alias {
            parent import {
                parent module {
                    contains block {
                        contains b: delete
                            where b.static_name = a.static_name,
                        contains e: expr {
                            contains n: name
                        } where e.static_name = b.static_name
                    }
                }
            }
        } where a.static_name = n.static_name;
        emit e;
    ";
    let planned = lower_r4_query(query);
    let block_edge = &planned.first.root.edges[0].target.edges[0].target.edges[0];
    assert!(
        matches!(block_edge.key, EdgeKey::Equal { .. }),
        "outer contains block can remain KeyedNested when inner `e` is not keyed on skipped `b`"
    );
    assert_eq!(
        block_edge.target.edges[1].key,
        EdgeKey::Unkeyed,
        "inner `e` binding sibling `n` must NOT key on skipped outer-keyed `b`"
    );

    // Force `e` to be keyed on `b` -> vm_analysis must reject with CyclicEdgeKey!
    let mut forced = planned.clone();
    let forced_block = &mut forced.first.root.edges[0].target.edges[0].target.edges[0];
    let b_slot = match forced_block.target.edges[0].target.capture {
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot.0,
        CaptureMode::Project => 0,
        CaptureMode::Local => panic!("b must be captured"),
    };
    forced_block.target.edges[1].key = static_name_key(0, b_slot);
    let comp = compiler::factory::new(QuietKit);
    assert_eq!(
        comp.compile_with_capabilities(&[], test_caps(), &[forced])
            .unwrap_err(),
        DirectCompileError::CyclicEdgeKey,
        "vm_analysis must reject transitive skipped-producer chain binding sibling `n`"
    );

    let src = b"imp x;{del x;expr(x);}";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 22, vec![1, 3]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_BLOCK, 0, 6, 22, vec![4, 5]),
            make_leaf_node(K_DELETE, 0, 7, 12, "x"),
            make_node(K_EXPR, 0, 13, 20, vec![6]),
            make_leaf_node(K_NAME, 0, 18, 19, "x"),
        ],
        static_names: vec![None, None, Some("x"), None, Some("x"), Some("x"), Some("x")],
    };
    let mut unkeyed = planned.clone();
    let unkeyed_block = &mut unkeyed.first.root.edges[0].target.edges[0].target.edges[0];
    unkeyed_block.key = EdgeKey::Unkeyed;
    let keyed_hits = run_plan(&provider, src, planned)?;
    let unkeyed_hits = run_plan(&provider, src, unkeyed)?;
    assert_eq!(keyed_hits, vec![(13, 20)]);
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

#[test]
fn r4_01_parent_before_start_with_nested_text_needle_after_anchor_matches()
-> Result<(), DirectTestError> {
    // Codex R4.01 second soundness defect:
    // Parent `e.start < a.start` combined with nested `n.text = a.text` occurring AFTER `a.start`
    // inside `e`! The dynamic needle pre-filter MUST classify this as `DynNeedleTarget::Nested`
    // and NOT clamp the search upper bound to `a.start + needle_len`!
    let query = "
        match a: alias {
            parent import {
                parent module {
                    contains e: block {
                        contains n: name where n.text = a.text
                    } where e.start < a.start
                }
            }
        };
        emit e;
    ";
    let mut plan = lower_r4_query(query);
    // Keep `contains e: block` unkeyed with inline `n.text = a.text` so `DescAxisData::dyn_needle`
    // is actively compiled and exercised on the unkeyed descendant fast path!
    let e_edge = &mut plan.first.root.edges[0].target.edges[0].target.edges[0];
    e_edge.key = EdgeKey::Unkeyed;
    let a_slot = match plan.first.root.capture {
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot,
        CaptureMode::Project => Count(0),
        CaptureMode::Local => panic!("a must be captured"),
    };
    let n_target = &mut e_edge.target.edges[0].target;
    if !n_target.tests.iter().any(|test| {
        matches!(
            test,
            StructuralTest::Join {
                self_prop: MatchProperty::Text,
                other_prop: MatchProperty::Text,
                comparison: Comparison::Equal,
                ..
            }
        )
    }) {
        n_target.tests.push(StructuralTest::Join {
            other_slot: a_slot,
            other_prop: MatchProperty::Text,
            self_prop: MatchProperty::Text,
            comparison: Comparison::Equal,
        });
    }

    let comp = compiler::factory::new(QuietKit);
    let compiled = comp.compile_with_capabilities(&[], test_caps(), std::slice::from_ref(&plan))?;
    assert!(
        compiled.body.clauses[0].vm.ops.iter().any(|op| {
            matches!(
                op,
                VmOp::DescendantAxis(data) if matches!(data.dyn_needle, DynNeedleTarget::Nested(_))
            )
        }),
        "R4.01: nested `n.text = a.text` must compile to `DynNeedleTarget::Nested`"
    );

    // Tree: `e: block` starts at 0 (< a.start = 5) and spans 0..19,
    // `a: alias` spans 5..8 ("foo"), and nested `n: name` inside `e` spans 14..17 ("foo") > a.start!
    // Old buggy clamping searched `[0 .. 4 + 3]` (truncating before the nested needle) and MISSED `"foo"` at 14..17!
    let src = b"{imp foo; use foo;} ";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 20, vec![1, 3]),
            make_node(K_IMPORT, 0, 1, 8, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 5, 8, "foo"),
            make_node(K_BLOCK, 0, 0, 19, vec![4]), // e.start = 0 < a.start = 5, e.end = 19
            make_leaf_node(K_NAME, 0, 14, 17, "foo"), // nested n.text = "foo" AFTER a.start = 5!
        ],
        static_names: vec![None, None, Some("foo"), None, Some("foo")],
    };

    let oracle_query = "
        match a: alias {
            parent import {
                parent module {
                    contains e: block {
                        contains n: name
                    } where e.start < a.start
                }
            }
        } where n.text = a.text;
        emit e;
    ";
    let oracle_plan = lower_r4_query(oracle_query);

    let hits = run_plan(&provider, src, plan)?;
    let oracle_hits = run_plan(&provider, src, oracle_plan)?;
    assert_eq!(
        hits,
        vec![(0, 19)],
        "R4.01: nested dynamic needle `n.text = a.text` occurring after `a.start` inside `e` (e.start < a.start) must NOT be pruned"
    );
    assert_eq!(hits, oracle_hits);
    Ok(())
}
