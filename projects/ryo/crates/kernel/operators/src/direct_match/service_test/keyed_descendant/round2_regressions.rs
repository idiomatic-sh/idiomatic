//! Round-2 adversarial kernel regression tests for keyed descendants & synthetic key slots:
//! - R2.03: Nested streaming keyed descendants never bypass an outer equality filter
//! - R2.04a: Outer-bound `KeyedNested` (`d.start > a.start`) caches its index ONCE in O(N)
//! - R2.04b: >8 simultaneously nested keyed descendants grow `DescKeyCache` cleanly
//! - R2.13: Synthetic `KeyOnly` slot preserves existential hit & window multiplicity

mod counting_provider;

use self::counting_provider::{
    CountingDescProvider, build_outer_bound_plan, lower_r3_query, r2_13_vocab,
};
use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_ir::ops::VmOp;
use super::super::super::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode};
use super::super::super::errors::DirectCompileError;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::{
    DirectTestError, QuietKit, RecordingPolicy, make_exec, make_leaf_node, make_node, test_caps,
};
use super::{
    DescTestProvider, F_NAMES, F_TARGETS, K_ALIAS, K_BLOCK, K_DELETE, K_EXPR, K_IMPORT, K_MODULE,
    K_NAME, direct_edge, run_plan, shape, single_plan, static_name_join, static_name_key,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::{Count, FieldCode, Offset};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchProperty, MatchValue, Navigation, Seal,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::cell::Cell;

#[test]
fn r2_03_nested_streaming_keyed_descendants_enforce_outer_equality() -> Result<(), DirectTestError>
{
    // Codex R2.03 exact 4-part counterexample:
    // 1. Owner alias `a` with key "x" (slot 1)
    // 2. Descendant `d: block` with TWO candidate children `c: expr` keyed "x" (slot 0, emitted) and "y"
    // 3. Nested streaming keyed descendant `inner: name` under EACH child `c` with key "x" (slot 2)
    // 4. BOTH child (slot 0) and nested (slot 2) captures exported (`c.start < inner.start`),
    //    and inline equality on `c` stripped (relying strictly on outer `EdgeKey::Equal` verification).
    let build_nested_stream_plan = |keyed: bool| {
        let inner_desc = direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            if keyed {
                static_name_key(2, 1)
            } else {
                EdgeKey::Unkeyed
            },
            shape(
                K_NAME,
                CaptureMode::Operand(Count(2)),
                if keyed {
                    Vec::new()
                } else {
                    vec![static_name_join(1)]
                },
                Vec::new(),
            ),
        );
        let child_expr = direct_edge(
            Navigation::Child,
            Seal::Exists,
            EdgeKey::Unkeyed,
            shape(
                K_EXPR,
                CaptureMode::Project,
                if keyed {
                    Vec::new()
                } else {
                    vec![static_name_join(1)]
                },
                vec![inner_desc],
            ),
        );
        let outer_desc = direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            if keyed {
                static_name_key(0, 1)
            } else {
                EdgeKey::Unkeyed
            },
            shape(K_BLOCK, CaptureMode::Local, Vec::new(), vec![child_expr]),
        );
        let owner_alias = direct_edge(
            Navigation::Field(FieldCode(F_NAMES)),
            Seal::Exists,
            EdgeKey::Unkeyed,
            shape(
                K_ALIAS,
                CaptureMode::Operand(Count(1)),
                Vec::new(),
                Vec::new(),
            ),
        );
        single_plan(
            shape(
                K_MODULE,
                CaptureMode::Local,
                Vec::new(),
                vec![owner_alias, outer_desc],
            ),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Start),
                comparison: Comparison::Less,
                right: MatchValue::Read(Count(2), MatchProperty::Start),
            }],
        )
    };

    // Tree: module -> alias("x"), block -> [expr("x") -> name("x"), expr("y") -> name("x")]
    let src = b"x;{x(x);y(x);}";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 14, vec![1, 2]),
            make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "x"),
            make_node(K_BLOCK, 0, 2, 14, vec![3, 5]),
            make_node(K_EXPR, 0, 3, 7, vec![4]), // child keyed "x" -> MUST match
            make_leaf_node(K_NAME, 0, 5, 6, "x"), // nested keyed "x"
            make_node(K_EXPR, 0, 8, 12, vec![6]), // child keyed "y" -> MUST NOT match!
            make_leaf_node(K_NAME, 0, 10, 11, "x"), // nested keyed "x"
        ],
        static_names: vec![
            None,
            Some("x"),
            None,
            Some("x"),
            Some("x"),
            Some("y"),
            Some("x"),
        ],
    };

    let keyed_hits = run_plan(&provider, src, build_nested_stream_plan(true))?;
    let unkeyed_hits = run_plan(&provider, src, build_nested_stream_plan(false))?;
    assert_eq!(
        keyed_hits,
        vec![(3, 7)],
        "R2.03: ONLY the 'x' child (3..7) must match; 'y' child (8..12) must be rejected"
    );
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

#[test]
fn r2_04_outer_bound_keyed_nested_descendant_builds_index_once_in_o_n()
-> Result<(), DirectTestError> {
    // R2.04: `contains imp { names: a }, contains d: delete { targets: dn where dn.static_name = a.static_name } where d.start > a.start`
    // With N=200 aliases and N=200 disjoint deletes, the index MUST be built ONCE (strictly O(N), not O(N^2)).
    const PAIR_COUNT: usize = 200;

    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog =
        compiler.compile_with_capabilities(&[], test_caps(), &[build_outer_bound_plan(true)])?;
    assert!(
        keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
            matches!(
                op,
                VmOp::DescendantAxis(data)
                    if matches!(
                        data.key_mode,
                        SibKeyMode::KeyedNested {
                            cacheable: AncScope::Track,
                            ..
                        }
                    )
            )
        }),
        "R2.04: outer-bound KeyedNested (d.start > a.start) must compile as strictly cacheable"
    );

    let mut nodes = vec![make_node(K_MODULE, 0, 0, 0, Vec::new())];
    let mut static_names: Vec<Option<String>> = vec![None];
    let mut top_children = Vec::with_capacity(PAIR_COUNT * 2);
    let mut pos = 0_u32;
    for idx in 0..PAIR_COUNT {
        let imp_idx = nodes.len();
        let alias_idx = imp_idx + 1;
        top_children.push(imp_idx);
        nodes.push(make_node(K_IMPORT, 0, pos, pos + 4, vec![alias_idx]));
        static_names.push(None);
        nodes.push(make_leaf_node(K_ALIAS, F_NAMES, pos + 2, pos + 4, "a"));
        static_names.push(Some(format!("a_{idx}")));
        pos += 5;
    }
    for idx in 0..PAIR_COUNT {
        let del_idx = nodes.len();
        let name_idx = del_idx + 1;
        top_children.push(del_idx);
        nodes.push(make_node(K_DELETE, 0, pos, pos + 4, vec![name_idx]));
        static_names.push(None);
        nodes.push(make_leaf_node(K_NAME, F_TARGETS, pos + 2, pos + 4, "d"));
        static_names.push(Some(format!("d_{idx}")));
        pos += 5;
    }
    nodes[0].facts.span.end = Offset(pos);
    nodes[0].children = top_children;
    let src = vec![b'x'; usize::try_from(pos).unwrap_or(0)];

    let provider = CountingDescProvider {
        nodes,
        static_names,
        children_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec.execute(
        &keyed_prog,
        FileContext::from("o_n.py"),
        ByteSlice::from(&*src),
    )?;
    assert!(
        hits.is_empty(),
        "all 200 aliases and 200 deletes are disjoint"
    );
    let calls = provider.children_calls.get();
    assert!(
        calls < 2_500,
        "R2.04: N=200 outer-bound KeyedNested must build index ONCE (expected <2500 children calls, got {calls}; O(N^2) would be >40,000)"
    );

    // Also verify exact span-order parity when deletes appear both before and after matching aliases.
    let parity_src = b"del a;imp a;imp b;del b;";
    let parity_provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 24, vec![1, 3, 5, 7]),
            make_node(K_DELETE, 0, 0, 5, vec![2]), // d.start=0 < a.start=10 -> must NOT match
            make_leaf_node(K_NAME, F_TARGETS, 4, 5, "a"),
            make_node(K_IMPORT, 0, 6, 11, vec![4]),
            make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "a"),
            make_node(K_IMPORT, 0, 12, 17, vec![6]),
            make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "b"),
            make_node(K_DELETE, 0, 18, 23, vec![8]), // d.start=18 > b.start=16 -> MUST match
            make_leaf_node(K_NAME, F_TARGETS, 22, 23, "b"),
        ],
        static_names: vec![
            None,
            None,
            Some("a"),
            None,
            Some("a"),
            None,
            Some("b"),
            None,
            Some("b"),
        ],
    };
    let keyed_parity = run_plan(&parity_provider, parity_src, build_outer_bound_plan(true))?;
    let unkeyed_parity = run_plan(&parity_provider, parity_src, build_outer_bound_plan(false))?;
    assert_eq!(keyed_parity, vec![(16, 17)]);
    assert_eq!(keyed_parity, unkeyed_parity);
    Ok(())
}

#[test]
fn r2_04_deeply_nested_keyed_descendants_grow_desc_cache_past_8_slots()
-> Result<(), DirectTestError> {
    // 10 nested keyed descendant levels (exceeding initial DESC_INDEX_SLOTS = 8):
    // Each level builds a keyed descendant index keyed off the previous level's inner-bound slot,
    // pinning all 10 slots simultaneously with `build_depth > 0` during recursive CollectKeys builds.
    const LEVELS: usize = 10;
    let mut inner_shape = shape(
        K_NAME,
        CaptureMode::Operand(Count(LEVELS)),
        Vec::new(),
        Vec::new(),
    );
    for level in (1..LEVELS).rev() {
        let child_desc = direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            static_name_key(level + 1, level),
            inner_shape,
        );
        inner_shape = shape(
            K_BLOCK,
            CaptureMode::Operand(Count(level)),
            Vec::new(),
            vec![child_desc],
        );
    }
    let root = shape(
        K_MODULE,
        CaptureMode::Local,
        Vec::new(),
        vec![
            direct_edge(
                Navigation::Field(FieldCode(F_NAMES)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                shape(K_ALIAS, CaptureMode::Project, Vec::new(), Vec::new()),
            ),
            direct_edge(
                Navigation::Descendant,
                Seal::Exists,
                static_name_key(1, 0),
                inner_shape,
            ),
        ],
    );

    let mut nodes = vec![make_node(K_MODULE, 0, 0, 20, vec![1, 2])];
    let mut static_names = vec![None, Some("k")];
    nodes.push(make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "k"));
    for _ in 1..LEVELS {
        let idx = nodes.len();
        nodes.push(make_node(K_BLOCK, 0, 2, 18, vec![idx + 1]));
        static_names.push(Some("k"));
    }
    nodes.push(make_leaf_node(K_NAME, 0, 10, 11, "k"));
    static_names.push(Some("k"));

    let provider = DescTestProvider {
        nodes,
        static_names,
    };
    let hits = run_plan(
        &provider,
        b"k;{deep_nested_10_k}",
        single_plan(root, Vec::new()),
    )?;
    assert_eq!(
        hits,
        vec![(0, 1)],
        "R2.04: 10 simultaneously nested keyed descendants must grow DescKeyCache cleanly without failing"
    );
    Ok(())
}

#[test]
fn r2_13_synthetic_key_slot_preserves_existential_hit_and_window_multiplicity()
-> Result<(), DirectTestError> {
    // R2.13: An existential keyed descendant whose target has NO user captures (`CaptureMode::KeyOnly`)
    // MUST lower to `AxisExec::ProbeExists` (NOT `StreamExists`) even when a window function
    // (`count_in_file`) is present, so 5 matching deletes produce 1 hit & window count == 1 (NOT 5).
    let vocab = r2_13_vocab();
    let tokens = ryo_ryoql::query_tokens::factory::new(instrumentation::Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), instrumentation::Off);
    let planner = ryo_plan::factory::new(parser, instrumentation::Off);

    let query = "
        match s: module {
            contains imp: import { names: a: alias },
            contains d: delete { targets: dn: name where dn.static_name = a.static_name }
        } where count_in_file(a.static_name) = 1;
        emit a;
    ";
    let keyed_plan = planner
        .lower_with_capabilities(query.into(), &vocab, Count(8), test_caps())
        .expect("query lowers cleanly");
    assert!(
        matches!(
            keyed_plan.first.root.edges[1].target.edges[0]
                .target
                .capture,
            CaptureMode::KeyOnly(_)
        ),
        "R2.13: synthetic key slot on Local target must use CaptureMode::KeyOnly"
    );

    // Build an unkeyed control plan for exact parity comparison.
    let mut unkeyed_plan = keyed_plan.clone();
    unkeyed_plan.first.root.edges[1].key = EdgeKey::Unkeyed;
    unkeyed_plan.first.root.edges[1].target.edges[0]
        .target
        .capture = CaptureMode::Local;
    unkeyed_plan.first.root.edges[1].target.edges[0]
        .target
        .tests
        .push(static_name_join(0));

    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog =
        compiler.compile_with_capabilities(&[], test_caps(), std::slice::from_ref(&keyed_plan))?;
    assert!(
        keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
            matches!(
                op,
                VmOp::DescendantAxis(data)
                    if matches!(data.key_mode, SibKeyMode::KeyedNested { .. })
                        && data.exec == AxisExec::ProbeExists
            )
        }),
        "R2.13: existential keyed descendant with synthetic KeyOnly slot must compile to AxisExec::ProbeExists even with window functions"
    );

    // Tree with 1 alias("x") and 5 matching delete("x") statements.
    // If ProbeExists erroneously became StreamExists, count_in_file(a.static_name) would be 5 != 1 (0 hits!).
    let src = b"imp x;del x;del x;del x;del x;del x;";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 36, vec![1, 3, 5, 7, 9, 11]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_DELETE, 0, 6, 11, vec![4]),
            make_leaf_node(K_NAME, F_TARGETS, 10, 11, "x"),
            make_node(K_DELETE, 0, 12, 17, vec![6]),
            make_leaf_node(K_NAME, F_TARGETS, 16, 17, "x"),
            make_node(K_DELETE, 0, 18, 23, vec![8]),
            make_leaf_node(K_NAME, F_TARGETS, 22, 23, "x"),
            make_node(K_DELETE, 0, 24, 29, vec![10]),
            make_leaf_node(K_NAME, F_TARGETS, 28, 29, "x"),
            make_node(K_DELETE, 0, 30, 35, vec![12]),
            make_leaf_node(K_NAME, F_TARGETS, 34, 35, "x"),
        ],
        static_names: vec![
            None,
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
            None,
            Some("x"),
        ],
    };

    let keyed_hits = run_plan(&provider, src, keyed_plan)?;
    let unkeyed_hits = run_plan(&provider, src, unkeyed_plan)?;
    assert_eq!(
        keyed_hits,
        vec![(4, 5)],
        "R2.13: window count_in_file(a.static_name) must equal 1 (NOT 5) and emit exactly 1 hit"
    );
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

#[test]
fn r2_04_nested_contains_shared_outer_where_key_is_acyclic_and_cacheable()
-> Result<(), DirectTestError> {
    // Regression for Python Ruff B020 / Go Revive range-val-in-closure:
    // An outer `contains block { contains n: name }` sharing a top-level `where a.static_name = n.static_name`
    // must infer `EdgeKey::Equal` on the outer `contains` WITHOUT redundantly keying the inner `contains`
    // on the same outer slot (which would break outer-invariant `CollectKeys` caching and trigger `CyclicEdgeKey`).
    let vocab = r2_13_vocab();
    let tokens = ryo_ryoql::query_tokens::factory::new(instrumentation::Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), instrumentation::Off);
    let planner = ryo_plan::factory::new(parser, instrumentation::Off);

    let query = "
        match s: module {
            contains imp: import { names: a: alias },
            contains block {
                contains n: name
            }
        } where a.static_name = n.static_name;
        emit a;
    ";
    let caps = ProviderCapabilities {
        multi_valued_fields: ryo_relations::description::types::MultiValuedFields::EMPTY
            .with(FieldCode(F_NAMES))
            .with(FieldCode(F_TARGETS)),
        ..test_caps()
    };
    let plan = planner
        .lower_with_capabilities(query.into(), &vocab, Count(8), caps)
        .expect("nested contains with shared outer where must lower cleanly");
    assert!(
        matches!(plan.first.root.edges[1].key, EdgeKey::Equal { .. }),
        "outer contains should infer KeyedNested EdgeKey::Equal"
    );
    assert_eq!(
        plan.first.root.edges[1].target.edges[0].key,
        EdgeKey::Unkeyed,
        "inner contains binding the outer KeyedNested sibling must remain Unkeyed to keep outer CollectKeys cacheable"
    );

    let src = b"imp x;imp y;{x}";
    let provider = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 15, vec![1, 3, 5]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_IMPORT, 0, 6, 11, vec![4]),
            make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            make_node(K_BLOCK, 0, 12, 15, vec![6]),
            make_leaf_node(K_NAME, 0, 13, 14, "x"),
        ],
        static_names: vec![None, None, Some("x"), None, Some("y"), None, Some("x")],
    };
    let hits = run_plan(&provider, src, plan)?;
    assert_eq!(
        hits,
        vec![(4, 5)],
        "only alias `x` matches nested `contains block {{ contains n: name }}`"
    );
    Ok(())
}

#[test]
fn r3_01_nested_before_start_bound_does_not_corrupt_shared_keyed_index()
-> Result<(), DirectTestError> {
    // Codex R3.01 exact counterexample in BOTH source orders:
    //   `imp x; {y}; imp y;`  -> alias `y` MUST match (block `{y}` precedes `imp y`)
    //   `imp y; {x}; imp x;`  -> alias `x` MUST match (block `{x}` precedes `imp x`)
    let query = "
        match s: module {
            contains imp: import { names: a: alias },
            contains block {
                contains n: name where n.start < a.start
            }
        } where a.static_name = n.static_name;
        emit a;
    ";
    let keyed_plan = lower_r3_query(query);
    assert!(
        matches!(keyed_plan.first.root.edges[1].key, EdgeKey::Equal { .. }),
        "outer contains block must infer KeyedNested EdgeKey::Equal"
    );
    // Unkeyed reference oracle: strip the key and move `n.static_name = a.static_name` inline on Local `n`.
    let mut unkeyed_plan = keyed_plan.clone();
    unkeyed_plan.first.root.edges[1].key = EdgeKey::Unkeyed;
    unkeyed_plan.first.root.edges[1].target.edges[0]
        .target
        .capture = CaptureMode::Local;
    unkeyed_plan.first.root.edges[1].target.edges[0]
        .target
        .tests
        .push(static_name_join(0));
    unkeyed_plan.first.conditions.clear();

    // Fixture 1: `imp x; {y}; imp y;`
    let src1 = b"imp x; {y}; imp y;";
    let prov1 = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 18, vec![1, 3, 5]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_BLOCK, 0, 7, 10, vec![4]),
            make_leaf_node(K_NAME, 0, 8, 9, "y"),
            make_node(K_IMPORT, 0, 12, 17, vec![6]),
            make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "y"),
        ],
        static_names: vec![None, None, Some("x"), None, Some("y"), None, Some("y")],
    };
    let keyed1 = run_plan(&prov1, src1, keyed_plan.clone())?;
    let unkeyed1 = run_plan(&prov1, src1, unkeyed_plan.clone())?;
    assert_eq!(keyed1, vec![(16, 17)], "R3.01: `imp y` must match `{{y}}`");
    assert_eq!(keyed1, unkeyed1);

    // Fixture 2: `imp y; {x}; imp x;` (reversed alias order)
    let src2 = b"imp y; {x}; imp x;";
    let prov2 = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 18, vec![1, 3, 5]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "y"),
            make_node(K_BLOCK, 0, 7, 10, vec![4]),
            make_leaf_node(K_NAME, 0, 8, 9, "x"),
            make_node(K_IMPORT, 0, 12, 17, vec![6]),
            make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "x"),
        ],
        static_names: vec![None, None, Some("y"), None, Some("x"), None, Some("x")],
    };
    let keyed2 = run_plan(&prov2, src2, keyed_plan)?;
    let unkeyed2 = run_plan(&prov2, src2, unkeyed_plan)?;
    assert_eq!(keyed2, vec![(16, 17)], "R3.01: `imp x` must match `{{x}}`");
    assert_eq!(keyed2, unkeyed2);
    Ok(())
}

#[test]
fn r3_01_first_with_absence_and_outer_dynamic_needle_preserve_exact_parity()
-> Result<(), DirectTestError> {
    // Part A: Self-contained `not exists` inside `first` under a `KeyedNested` descendant MUST NOT
    // be skipped during `CollectKeys` (skipping it would let the invalid first expr win `first`
    // and drop the valid second expr's key `y` from the shared index!).
    let self_contained_first = "
        match a: alias {
            parent import {
                parent module {
                    contains block {
                        first contains expr {
                            not exists contains delete,
                            contains n: name
                        }
                    }
                }
            }
        } where a.static_name = n.static_name;
        emit a;
    ";
    let unkeyed_first = lower_r3_query(self_contained_first);
    let mut keyed_first = unkeyed_first.clone();
    keyed_first.first.root.edges[0].target.edges[0].target.edges[0].key = static_name_key(1, 0);

    // Tree: imp x; imp y; { expr(del, x); expr(y); }
    let src_first = b"imp x;imp y;{del x;y;}";
    let prov_first = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 22, vec![1, 3, 5]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_IMPORT, 0, 6, 11, vec![4]),
            make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            make_node(K_BLOCK, 0, 12, 22, vec![6, 9]),
            make_node(K_EXPR, 0, 13, 18, vec![7, 8]),
            make_leaf_node(K_DELETE, 0, 13, 16, "d"),
            make_leaf_node(K_NAME, 0, 17, 18, "x"),
            make_node(K_EXPR, 0, 19, 21, vec![10]),
            make_leaf_node(K_NAME, 0, 19, 20, "y"),
        ],
        static_names: vec![
            None,
            None,
            Some("x"),
            None,
            Some("y"),
            None,
            None,
            None,
            Some("x"),
            None,
            Some("y"),
        ],
    };
    let kh_first = run_plan(&prov_first, src_first, keyed_first)?;
    let uh_first = run_plan(&prov_first, src_first, unkeyed_first)?;
    assert_eq!(
        kh_first,
        vec![(10, 11)],
        "R3.01: `first` must reject expr1 (has delete) and collect key `y` from expr2"
    );
    assert_eq!(kh_first, uh_first);
    Ok(())
}

#[test]
fn r3_01_outer_dependent_absence_under_first_is_marked_uncacheable() -> Result<(), DirectTestError>
{
    // Part B: Outer-dependent `not exists` inside `first` MUST be marked uncacheable by BOTH
    // `keys/cacheable.rs` (remains Unkeyed) AND `vm_analysis.rs` (hand-crafted KeyedNested fails).
    let outer_dep_first = "
        match a: alias {
            parent import {
                parent module {
                    contains block {
                        first contains expr {
                            not exists contains d: delete {
                                targets: dn: name where dn.static_name = a.static_name
                            },
                            contains n: name
                        }
                    }
                }
            }
        } where a.static_name = n.static_name;
        emit a;
    ";
    let planned_outer_first = lower_r3_query(outer_dep_first);
    assert_eq!(
        planned_outer_first.first.root.edges[0].target.edges[0]
            .target
            .edges[0]
            .key,
        EdgeKey::Unkeyed,
        "R3.01: outer-dependent `not exists` inside `first` MUST remain Unkeyed"
    );
    let mut forced_keyed = planned_outer_first.clone();
    forced_keyed.first.root.edges[0].target.edges[0]
        .target
        .edges[0]
        .key = static_name_key(1, 0);
    let comp = compiler::factory::new(QuietKit);
    assert_eq!(
        comp.compile_with_capabilities(&[], test_caps(), &[forced_keyed])
            .unwrap_err(),
        DirectCompileError::CyclicEdgeKey,
        "R3.01: vm_analysis must reject forced KeyedNested with outer-dependent `not exists` under `first`"
    );

    // Executing the unkeyed plan handles both aliases accurately even though `first` picks
    // different `expr` winners for `x` (skips expr1 due to `del x`) vs `y` (keeps expr1).
    let src_outer = b"imp x;imp y;{del x,y;x;}";
    let prov_outer = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 24, vec![1, 3, 5]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_IMPORT, 0, 6, 11, vec![4]),
            make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            make_node(K_BLOCK, 0, 12, 24, vec![6, 10]),
            make_node(K_EXPR, 0, 13, 20, vec![7, 9]),
            make_node(K_DELETE, 0, 13, 18, vec![8]),
            make_leaf_node(K_NAME, F_TARGETS, 17, 18, "x"),
            make_leaf_node(K_NAME, 0, 19, 20, "y"),
            make_node(K_EXPR, 0, 21, 23, vec![11]),
            make_leaf_node(K_NAME, 0, 21, 22, "x"),
        ],
        static_names: vec![
            None,
            None,
            Some("x"),
            None,
            Some("y"),
            None,
            None,
            None,
            Some("x"),
            Some("y"),
            None,
            Some("x"),
        ],
    };
    let outer_hits = run_plan(&prov_outer, src_outer, planned_outer_first)?;
    assert_eq!(
        outer_hits,
        vec![(4, 5), (10, 11)],
        "R3.01: unkeyed outer-dependent `first` matches both `x` (via expr2) and `y` (via expr1)"
    );
    Ok(())
}

#[test]
fn r3_01_outer_dynamic_text_needle_does_not_prune_collect_keys() -> Result<(), DirectTestError> {
    let dyn_needle_query = "
        match s: module {
            contains imp: import { names: a: alias },
            contains block {
                contains n: name where n.text = a.text
            }
        } where a.static_name = n.static_name;
        emit a;
    ";
    let keyed_needle = lower_r3_query(dyn_needle_query);
    assert!(
        matches!(keyed_needle.first.root.edges[1].key, EdgeKey::Equal { .. }),
        "outer dynamic text needle under `exists` remains cacheable once ignored during CollectKeys"
    );
    let mut unkeyed_needle = keyed_needle.clone();
    unkeyed_needle.first.root.edges[1].key = EdgeKey::Unkeyed;
    unkeyed_needle.first.root.edges[1].target.edges[0]
        .target
        .capture = CaptureMode::Local;
    unkeyed_needle.first.root.edges[1].target.edges[0]
        .target
        .tests
        .push(static_name_join(0));
    unkeyed_needle.first.conditions.clear();

    // `imp x;` appears first, `{y}` has no `x` bytes at all, `imp y;` appears second -> MUST match `y`!
    let src_needle = b"imp x; {y}; imp y;";
    let prov_needle = DescTestProvider {
        nodes: vec![
            make_node(K_MODULE, 0, 0, 18, vec![1, 3, 5]),
            make_node(K_IMPORT, 0, 0, 5, vec![2]),
            make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            make_node(K_BLOCK, 0, 7, 10, vec![4]),
            make_leaf_node(K_NAME, 0, 8, 9, "y"),
            make_node(K_IMPORT, 0, 12, 17, vec![6]),
            make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "y"),
        ],
        static_names: vec![None, None, Some("x"), None, Some("y"), None, Some("y")],
    };
    let kh_needle = run_plan(&prov_needle, src_needle, keyed_needle)?;
    let uh_needle = run_plan(&prov_needle, src_needle, unkeyed_needle)?;
    assert_eq!(
        kh_needle,
        vec![(16, 17)],
        "R3.01: outer dynamic text needle for `x` must not prune `{{y}}` during CollectKeys"
    );
    assert_eq!(kh_needle, uh_needle);
    Ok(())
}
