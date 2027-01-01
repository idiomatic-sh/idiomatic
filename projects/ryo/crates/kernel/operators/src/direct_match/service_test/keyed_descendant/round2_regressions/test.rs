//! Round-2 adversarial kernel regression tests for keyed descendants & synthetic key slots:
//! - R2.03: Nested streaming keyed descendants never bypass an outer equality filter
//! - R2.04a: Outer-bound `KeyedNested` (`d.start > a.start`) caches its index ONCE in O(N)
//! - R2.04b: >8 simultaneously nested keyed descendants grow `DescKeyCache` cleanly
//! - R2.13: Synthetic `KeyOnly` slot preserves existential hit & window multiplicity

#![cfg(test)]

use super::super::super::super::concepts::compiler;
use super::super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::super::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode};
use super::super::super::super::concepts::vm_ops::schema::VmOp;
use super::super::super::super::errors::DirectCompileError;
use super::super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::super::fixtures::{
    self as kd_fixtures, DescTestProvider, F_NAMES, F_TARGETS, K_ALIAS, K_BLOCK, K_DELETE, K_EXPR,
    K_IMPORT, K_MODULE, K_NAME,
};
use super::fixtures::{self as r2_fixtures, CountingDescProvider};
use ryo_language::ProviderCapabilities;
use ryo_language::{Count, FieldCode, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchProperty, MatchValue, Navigation, Seal,
};
use ryo_plan::query_builder::interface::QueryBuilderServicePort as _;
use ryo_plan::query_builder::schema::{
    AutoAnchor, ContextEdge, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::{
    BranchCount, ContextAxis, FactCondition, FactExpr, FactProperty, NodeTest,
};
use ryo_plan::query_builder::types::{OrderComparison, SuppressionPolicy};
use ryo_relations::description::types::MultiValuedFields;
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
        let inner_desc = kd_fixtures::direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            if keyed {
                kd_fixtures::static_name_key(2, 1)
            } else {
                EdgeKey::Unkeyed
            },
            kd_fixtures::shape(
                K_NAME,
                CaptureMode::Operand(Count(2)),
                if keyed {
                    Vec::new()
                } else {
                    vec![kd_fixtures::static_name_join(1)]
                },
                Vec::new(),
            ),
        );
        let child_expr = kd_fixtures::direct_edge(
            Navigation::Child,
            Seal::Exists,
            EdgeKey::Unkeyed,
            kd_fixtures::shape(
                K_EXPR,
                CaptureMode::Project,
                if keyed {
                    Vec::new()
                } else {
                    vec![kd_fixtures::static_name_join(1)]
                },
                vec![inner_desc],
            ),
        );
        let outer_desc = kd_fixtures::direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            if keyed {
                kd_fixtures::static_name_key(0, 1)
            } else {
                EdgeKey::Unkeyed
            },
            kd_fixtures::shape(K_BLOCK, CaptureMode::Local, Vec::new(), vec![child_expr]),
        );
        let owner_alias = kd_fixtures::direct_edge(
            Navigation::Field(FieldCode(F_NAMES)),
            Seal::Exists,
            EdgeKey::Unkeyed,
            kd_fixtures::shape(
                K_ALIAS,
                CaptureMode::Operand(Count(1)),
                Vec::new(),
                Vec::new(),
            ),
        );
        kd_fixtures::single_plan(
            kd_fixtures::shape(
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
            harness::make_node(K_MODULE, 0, 0, 14, vec![1, 2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "x"),
            harness::make_node(K_BLOCK, 0, 2, 14, vec![3, 5]),
            harness::make_node(K_EXPR, 0, 3, 7, vec![4]), // child keyed "x" -> MUST match
            harness::make_leaf_node(K_NAME, 0, 5, 6, "x"), // nested keyed "x"
            harness::make_node(K_EXPR, 0, 8, 12, vec![6]), // child keyed "y" -> MUST NOT match!
            harness::make_leaf_node(K_NAME, 0, 10, 11, "x"), // nested keyed "x"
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

    let keyed_hits = kd_fixtures::run_plan(&provider, src, build_nested_stream_plan(true))?;
    let unkeyed_hits = kd_fixtures::run_plan(&provider, src, build_nested_stream_plan(false))?;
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
    let keyed_prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[r2_fixtures::build_outer_bound_plan(true)],
    )?;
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

    let mut nodes = vec![harness::make_node(K_MODULE, 0, 0, 0, Vec::new())];
    let mut static_names: Vec<Option<String>> = vec![None];
    let mut top_children = Vec::with_capacity(PAIR_COUNT * 2);
    let mut pos = 0_u32;
    for idx in 0..PAIR_COUNT {
        let imp_idx = nodes.len();
        let alias_idx = imp_idx + 1;
        top_children.push(imp_idx);
        nodes.push(harness::make_node(
            K_IMPORT,
            0,
            pos,
            pos + 4,
            vec![alias_idx],
        ));
        static_names.push(None);
        nodes.push(harness::make_leaf_node(
            K_ALIAS,
            F_NAMES,
            pos + 2,
            pos + 4,
            "a",
        ));
        static_names.push(Some(format!("a_{idx}")));
        pos += 5;
    }
    for idx in 0..PAIR_COUNT {
        let del_idx = nodes.len();
        let name_idx = del_idx + 1;
        top_children.push(del_idx);
        nodes.push(harness::make_node(
            K_DELETE,
            0,
            pos,
            pos + 4,
            vec![name_idx],
        ));
        static_names.push(None);
        nodes.push(harness::make_leaf_node(
            K_NAME,
            F_TARGETS,
            pos + 2,
            pos + 4,
            "d",
        ));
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
    let hits = super::super::super::harness::fixtures::run_screened(
        &provider,
        &keyed_prog,
        "o_n.py",
        &src,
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
            harness::make_node(K_MODULE, 0, 0, 24, vec![1, 3, 5, 7]),
            harness::make_node(K_DELETE, 0, 0, 5, vec![2]), // d.start=0 < a.start=10 -> must NOT match
            harness::make_leaf_node(K_NAME, F_TARGETS, 4, 5, "a"),
            harness::make_node(K_IMPORT, 0, 6, 11, vec![4]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "a"),
            harness::make_node(K_IMPORT, 0, 12, 17, vec![6]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "b"),
            harness::make_node(K_DELETE, 0, 18, 23, vec![8]), // d.start=18 > b.start=16 -> MUST match
            harness::make_leaf_node(K_NAME, F_TARGETS, 22, 23, "b"),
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
    let keyed_parity = kd_fixtures::run_plan(
        &parity_provider,
        parity_src,
        r2_fixtures::build_outer_bound_plan(true),
    )?;
    let unkeyed_parity = kd_fixtures::run_plan(
        &parity_provider,
        parity_src,
        r2_fixtures::build_outer_bound_plan(false),
    )?;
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
    let mut inner_shape = kd_fixtures::shape(
        K_NAME,
        CaptureMode::Operand(Count(LEVELS)),
        Vec::new(),
        Vec::new(),
    );
    for level in (1..LEVELS).rev() {
        let child_desc = kd_fixtures::direct_edge(
            Navigation::Descendant,
            Seal::Exists,
            kd_fixtures::static_name_key(level + 1, level),
            inner_shape,
        );
        inner_shape = kd_fixtures::shape(
            K_BLOCK,
            CaptureMode::Operand(Count(level)),
            Vec::new(),
            vec![child_desc],
        );
    }
    let root = kd_fixtures::shape(
        K_MODULE,
        CaptureMode::Local,
        Vec::new(),
        vec![
            kd_fixtures::direct_edge(
                Navigation::Field(FieldCode(F_NAMES)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                kd_fixtures::shape(K_ALIAS, CaptureMode::Project, Vec::new(), Vec::new()),
            ),
            kd_fixtures::direct_edge(
                Navigation::Descendant,
                Seal::Exists,
                kd_fixtures::static_name_key(1, 0),
                inner_shape,
            ),
        ],
    );

    let mut nodes = vec![harness::make_node(K_MODULE, 0, 0, 20, vec![1, 2])];
    let mut static_names = vec![None, Some("k")];
    nodes.push(harness::make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "k"));
    for _ in 1..LEVELS {
        let idx = nodes.len();
        nodes.push(harness::make_node(K_BLOCK, 0, 2, 18, vec![idx + 1]));
        static_names.push(Some("k"));
    }
    nodes.push(harness::make_leaf_node(K_NAME, 0, 10, 11, "k"));
    static_names.push(Some("k"));

    let provider = DescTestProvider {
        nodes,
        static_names,
    };
    let hits = kd_fixtures::run_plan(
        &provider,
        b"k;{deep_nested_10_k}",
        kd_fixtures::single_plan(root, Vec::new()),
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
    let vocab = r2_fixtures::r2_13_vocab();
    let builder = r2_fixtures::make_query_builder();

    let mut imp = r2_fixtures::named_node("import", "imp");
    imp.auto_edges.push(ContextEdge::direct(
        ContextAxis::Field("names".into()),
        r2_fixtures::named_node("alias", "a"),
    ));
    let mut dn = r2_fixtures::named_node("name", "dn");
    dn.auto_tests.push(NodeTest::Join {
        other: "a".into(),
        other_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        self_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        comparison: OrderComparison::Equal,
    });
    let mut del = r2_fixtures::named_node("delete", "d");
    del.auto_edges.push(ContextEdge::direct(
        ContextAxis::Field("targets".into()),
        dn,
    ));
    let mut root = r2_fixtures::named_node("module", "s");
    root.auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, imp));
    root.auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, del));
    let mut clause = QueryClause::matching(root);
    clause.conditions.push(FactCondition::eq(
        FactExpr::CountInFile(Box::new(FactExpr::fact("a", SyntaxProperty::StaticName))),
        FactExpr::int(1_i64),
    ));
    let spec = QuerySpec::of(RuleArm::Emit {
        clause,
        primary: "a".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let keyed_plan = builder
        .build_match(&spec, &vocab, Count(8), harness::test_caps())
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
        .push(kd_fixtures::static_name_join(0));

    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        std::slice::from_ref(&keyed_plan),
    )?;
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
            harness::make_node(K_MODULE, 0, 0, 36, vec![1, 3, 5, 7, 9, 11]),
            harness::make_node(K_IMPORT, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            harness::make_node(K_DELETE, 0, 6, 11, vec![4]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 10, 11, "x"),
            harness::make_node(K_DELETE, 0, 12, 17, vec![6]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 16, 17, "x"),
            harness::make_node(K_DELETE, 0, 18, 23, vec![8]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 22, 23, "x"),
            harness::make_node(K_DELETE, 0, 24, 29, vec![10]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 28, 29, "x"),
            harness::make_node(K_DELETE, 0, 30, 35, vec![12]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 34, 35, "x"),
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

    let keyed_hits = kd_fixtures::run_plan(&provider, src, keyed_plan)?;
    let unkeyed_hits = kd_fixtures::run_plan(&provider, src, unkeyed_plan)?;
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
    // Regression for loop-variable capture inside nested closures:
    // An outer `contains block { contains n: name }` sharing a top-level `where a.static_name = n.static_name`
    // must infer `EdgeKey::Equal` on the outer `contains` WITHOUT redundantly keying the inner `contains`
    // on the same outer slot (which would break outer-invariant `CollectKeys` caching and trigger `CyclicEdgeKey`).
    let vocab = r2_fixtures::r2_13_vocab();
    let builder = r2_fixtures::make_query_builder();

    let mut imp = r2_fixtures::named_node("import", "imp");
    imp.auto_edges.push(ContextEdge::direct(
        ContextAxis::Field("names".into()),
        r2_fixtures::named_node("alias", "a"),
    ));
    let mut block = AutoAnchor::kind("block");
    block.auto_edges.push(ContextEdge::direct(
        ContextAxis::Contains,
        r2_fixtures::named_node("name", "n"),
    ));
    let mut root = r2_fixtures::named_node("module", "s");
    root.auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, imp));
    root.auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, block));
    let mut clause = QueryClause::matching(root);
    clause.conditions.push(FactCondition::eq(
        FactExpr::fact("a", SyntaxProperty::StaticName),
        FactExpr::fact("n", SyntaxProperty::StaticName),
    ));
    let spec = QuerySpec::of(RuleArm::Emit {
        clause,
        primary: "a".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let caps = ProviderCapabilities {
        multi_valued_fields: MultiValuedFields::EMPTY | FieldCode(F_NAMES) | FieldCode(F_TARGETS),
        ..harness::test_caps()
    };
    let plan = builder
        .build_match(&spec, &vocab, Count(8), caps)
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
            harness::make_node(K_MODULE, 0, 0, 15, vec![1, 3, 5]),
            harness::make_node(K_IMPORT, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            harness::make_node(K_IMPORT, 0, 6, 11, vec![4]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            harness::make_node(K_BLOCK, 0, 12, 15, vec![6]),
            harness::make_leaf_node(K_NAME, 0, 13, 14, "x"),
        ],
        static_names: vec![None, None, Some("x"), None, Some("y"), None, Some("x")],
    };
    let hits = kd_fixtures::run_plan(&provider, src, plan)?;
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
    let mut imp = r2_fixtures::named_node("import", "imp");
    imp.auto_edges.push(ContextEdge::direct(
        ContextAxis::Field("names".into()),
        r2_fixtures::named_node("alias", "a"),
    ));
    let mut name = r2_fixtures::named_node("name", "n");
    name.auto_tests.push(NodeTest::Join {
        other: "a".into(),
        other_prop: FactProperty::Start,
        self_prop: FactProperty::Start,
        comparison: OrderComparison::Less,
    });
    let mut block = AutoAnchor::kind("block");
    block
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, name));
    let mut root = r2_fixtures::named_node("module", "s");
    root.auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, imp));
    root.auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, block));
    let mut clause = QueryClause::matching(root);
    clause.conditions.push(FactCondition::eq(
        FactExpr::fact("a", SyntaxProperty::StaticName),
        FactExpr::fact("n", SyntaxProperty::StaticName),
    ));
    let spec = QuerySpec::of(RuleArm::Emit {
        clause,
        primary: "a".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let keyed_plan = r2_fixtures::lower_r3_spec(&spec);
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
        .push(kd_fixtures::static_name_join(0));
    unkeyed_plan.first.conditions.clear();

    // Fixture 1: `imp x; {y}; imp y;`
    let src1 = b"imp x; {y}; imp y;";
    let prov1 = DescTestProvider {
        nodes: vec![
            harness::make_node(K_MODULE, 0, 0, 18, vec![1, 3, 5]),
            harness::make_node(K_IMPORT, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            harness::make_node(K_BLOCK, 0, 7, 10, vec![4]),
            harness::make_leaf_node(K_NAME, 0, 8, 9, "y"),
            harness::make_node(K_IMPORT, 0, 12, 17, vec![6]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "y"),
        ],
        static_names: vec![None, None, Some("x"), None, Some("y"), None, Some("y")],
    };
    let keyed1 = kd_fixtures::run_plan(&prov1, src1, keyed_plan.clone())?;
    let unkeyed1 = kd_fixtures::run_plan(&prov1, src1, unkeyed_plan.clone())?;
    assert_eq!(keyed1, vec![(16, 17)], "R3.01: `imp y` must match `{{y}}`");
    assert_eq!(keyed1, unkeyed1);

    // Fixture 2: `imp y; {x}; imp x;` (reversed alias order)
    let src2 = b"imp y; {x}; imp x;";
    let prov2 = DescTestProvider {
        nodes: vec![
            harness::make_node(K_MODULE, 0, 0, 18, vec![1, 3, 5]),
            harness::make_node(K_IMPORT, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "y"),
            harness::make_node(K_BLOCK, 0, 7, 10, vec![4]),
            harness::make_leaf_node(K_NAME, 0, 8, 9, "x"),
            harness::make_node(K_IMPORT, 0, 12, 17, vec![6]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "x"),
        ],
        static_names: vec![None, None, Some("y"), None, Some("x"), None, Some("x")],
    };
    let keyed2 = kd_fixtures::run_plan(&prov2, src2, keyed_plan)?;
    let unkeyed2 = kd_fixtures::run_plan(&prov2, src2, unkeyed_plan)?;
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
    let mut expr = AutoAnchor::kind("expr");
    expr.auto_edges.push(r2_fixtures::sealed_edge(
        ContextAxis::Child,
        BranchCount::Absent,
        AutoAnchor::kind("delete"),
    ));
    expr.auto_edges.push(ContextEdge::direct(
        ContextAxis::Child,
        r2_fixtures::named_node("name", "n"),
    ));
    let mut block = AutoAnchor::kind("block");
    block.auto_edges.push(r2_fixtures::sealed_edge(
        ContextAxis::Child,
        BranchCount::First,
        expr,
    ));
    let mut module = AutoAnchor::kind("module");
    module
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, block));
    let mut import = AutoAnchor::kind("import");
    import
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Parent, module));
    let mut alias = r2_fixtures::named_node("alias", "a");
    alias
        .auto_tests
        .push(NodeTest::TextIn(vec!["x".into(), "y".into()]));
    alias
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Parent, import));
    let mut clause = QueryClause::matching(alias);
    clause.conditions.push(FactCondition::eq(
        FactExpr::fact("a", SyntaxProperty::StaticName),
        FactExpr::fact("n", SyntaxProperty::StaticName),
    ));
    let self_contained_first = QuerySpec::of(RuleArm::Emit {
        clause,
        primary: "a".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let unkeyed_first = r2_fixtures::lower_r3_spec(&self_contained_first);
    let mut keyed_first = unkeyed_first.clone();
    keyed_first.first.root.edges[0].target.edges[0].target.edges[0].key =
        kd_fixtures::static_name_key(1, 0);

    // Tree: imp x; imp y; { expr(del, x); expr(y); }
    let src_first = b"imp x;imp y;{del x;y;}";
    let prov_first = DescTestProvider {
        nodes: vec![
            harness::make_node(K_MODULE, 0, 0, 22, vec![1, 3, 5]),
            harness::make_node(K_IMPORT, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            harness::make_node(K_IMPORT, 0, 6, 11, vec![4]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            harness::make_node(K_BLOCK, 0, 12, 22, vec![6, 9]),
            harness::make_node(K_EXPR, 0, 13, 18, vec![7, 8]),
            harness::make_leaf_node(K_DELETE, 0, 13, 16, "d"),
            harness::make_leaf_node(K_NAME, 0, 17, 18, "x"),
            harness::make_node(K_EXPR, 0, 19, 21, vec![10]),
            harness::make_leaf_node(K_NAME, 0, 19, 20, "y"),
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
    let kh_first = kd_fixtures::run_plan(&prov_first, src_first, keyed_first)?;
    let uh_first = kd_fixtures::run_plan(&prov_first, src_first, unkeyed_first)?;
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
    let mut dn = r2_fixtures::named_node("name", "dn");
    dn.auto_tests.push(NodeTest::Join {
        other: "a".into(),
        other_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        self_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        comparison: OrderComparison::Equal,
    });
    let mut del = r2_fixtures::named_node("delete", "d");
    del.auto_edges.push(ContextEdge::direct(
        ContextAxis::Field("targets".into()),
        dn,
    ));
    let mut expr = AutoAnchor::kind("expr");
    expr.auto_edges.push(r2_fixtures::sealed_edge(
        ContextAxis::Child,
        BranchCount::Absent,
        del,
    ));
    expr.auto_edges.push(ContextEdge::direct(
        ContextAxis::Child,
        r2_fixtures::named_node("name", "n"),
    ));
    let mut block = AutoAnchor::kind("block");
    block.auto_edges.push(r2_fixtures::sealed_edge(
        ContextAxis::Child,
        BranchCount::First,
        expr,
    ));
    let mut module = AutoAnchor::kind("module");
    module
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Contains, block));
    let mut import = AutoAnchor::kind("import");
    import
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Parent, module));
    let mut alias = r2_fixtures::named_node("alias", "a");
    alias
        .auto_tests
        .push(NodeTest::TextIn(vec!["x".into(), "y".into()]));
    alias
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Parent, import));
    let mut clause = QueryClause::matching(alias);
    clause.conditions.push(FactCondition::eq(
        FactExpr::fact("a", SyntaxProperty::StaticName),
        FactExpr::fact("n", SyntaxProperty::StaticName),
    ));
    let outer_dep_first = QuerySpec::of(RuleArm::Emit {
        clause,
        primary: "a".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let planned_outer_first = r2_fixtures::lower_r3_spec(&outer_dep_first);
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
        .key = kd_fixtures::static_name_key(1, 0);
    let comp = compiler::factory::new(QuietKit);
    assert_eq!(
        comp.compile_with_capabilities(&[], harness::test_caps(), &[forced_keyed])
            .unwrap_err(),
        DirectCompileError::CyclicEdgeKey,
        "R3.01: vm_analysis must reject forced KeyedNested with outer-dependent `not exists` under `first`"
    );

    // Executing the unkeyed plan handles both aliases accurately even though `first` picks
    // different `expr` winners for `x` (skips expr1 due to `del x`) vs `y` (keeps expr1).
    let src_outer = b"imp x;imp y;{del x,y;x;}";
    let prov_outer = DescTestProvider {
        nodes: vec![
            harness::make_node(K_MODULE, 0, 0, 24, vec![1, 3, 5]),
            harness::make_node(K_IMPORT, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            harness::make_node(K_IMPORT, 0, 6, 11, vec![4]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            harness::make_node(K_BLOCK, 0, 12, 24, vec![6, 10]),
            harness::make_node(K_EXPR, 0, 13, 20, vec![7, 9]),
            harness::make_node(K_DELETE, 0, 13, 18, vec![8]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 17, 18, "x"),
            harness::make_leaf_node(K_NAME, 0, 19, 20, "y"),
            harness::make_node(K_EXPR, 0, 21, 23, vec![11]),
            harness::make_leaf_node(K_NAME, 0, 21, 22, "x"),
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
    let outer_hits = kd_fixtures::run_plan(&prov_outer, src_outer, planned_outer_first)?;
    assert_eq!(
        outer_hits,
        vec![(4, 5), (10, 11)],
        "R3.01: unkeyed outer-dependent `first` matches both `x` (via expr2) and `y` (via expr1)"
    );
    Ok(())
}
