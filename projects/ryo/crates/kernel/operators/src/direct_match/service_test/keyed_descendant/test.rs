//! Executable kernel proofs for O(1) hash-indexed Keyed Descendant (`contains`) execution:
//! - `KeyedRoot` descendant join with `not exists parent delete` (`AncScope::Track` `anc_pool`) and `r.start < a.start`
//! - `KeyedNested` descendant join (`contains d: delete { targets: dn: name }`) with multi-valued & duplicate targets
//! - Re-entrant nested keyed descendants (`KeyedRoot`, `KeyedNested`, `CollectLast`, `ProbeAbsent`) and unkeyed parity
//! - Compile-time rejection of unsupported `FieldIndex` / token-target `EdgeKey::Equal` on `Navigation::Descendant`

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_ir::schema::{AncScope, SibKeyMode};
use super::super::super::concepts::vm_ops::schema::VmOp;
use super::super::super::errors::DirectCompileError;
use super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::fixtures::{
    self, DescTestProvider, F_NAMES, F_TARGETS, K_ALIAS, K_BLOCK, K_DELETE, K_EXPR, K_IMPORT,
    K_MODULE, K_NAME,
};
use ryo_language::{Count, FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, LineSpatialFilter, MatchCondition, MatchElement, MatchPlan,
    MatchProperty, MatchValue, Navigation, Seal, StructuralMatch, StructuralTest,
};

fn build_keyed_root_plan(keyed: bool) -> MatchPlan {
    let name_tests = vec![
        fixtures::static_name_join(0),
        StructuralTest::Join {
            other_slot: Count(0),
            other_prop: MatchProperty::Start,
            self_prop: MatchProperty::Start,
            comparison: Comparison::Less,
        },
    ];
    let not_parent_delete = fixtures::direct_edge(
        Navigation::Parent,
        Seal::Absent,
        EdgeKey::Unkeyed,
        fixtures::shape(K_DELETE, CaptureMode::Local, Vec::new(), Vec::new()),
    );
    let (r_key, r_cap) = if keyed {
        (
            fixtures::static_name_key(1, 0),
            CaptureMode::Operand(Count(1)),
        )
    } else {
        (EdgeKey::Unkeyed, CaptureMode::Local)
    };
    let name_edge = fixtures::direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        r_key,
        fixtures::shape(K_NAME, r_cap, name_tests, vec![not_parent_delete]),
    );
    fixtures::single_plan(
        fixtures::shape(
            K_MODULE,
            CaptureMode::Local,
            Vec::new(),
            vec![fixtures::import_alias_desc_edge(), name_edge],
        ),
        Vec::new(),
    )
}

#[test]
fn keyed_root_descendant_honors_parent_guard_and_dynamic_bound_with_unkeyed_parity()
-> Result<(), DirectTestError> {
    let src = b"del a;use b;imp a;imp b;imp c;use c;";
    let provider = DescTestProvider {
        nodes: vec![
            harness::make_node(K_MODULE, 0, 0, 36, vec![1, 3, 5, 7, 9, 11]),
            harness::make_node(K_DELETE, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 4, 5, "a"),
            harness::make_node(K_EXPR, 0, 6, 11, vec![4]),
            harness::make_leaf_node(K_NAME, 0, 10, 11, "b"),
            harness::make_node(K_IMPORT, 0, 12, 17, vec![6]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "a"),
            harness::make_node(K_IMPORT, 0, 18, 23, vec![8]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 22, 23, "b"),
            harness::make_node(K_IMPORT, 0, 24, 29, vec![10]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 28, 29, "c"),
            harness::make_node(K_EXPR, 0, 30, 35, vec![12]),
            harness::make_leaf_node(K_NAME, 0, 34, 35, "c"),
        ],
        static_names: vec![
            None,
            None,
            Some("a"),
            None,
            Some("b"),
            None,
            Some("a"),
            None,
            Some("b"),
            None,
            Some("c"),
            None,
            Some("c"),
        ],
    };
    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[build_keyed_root_plan(true)],
    )?;
    assert!(keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
        matches!(
            op,
            VmOp::DescendantAxis(data)
                if matches!(data.key_mode, SibKeyMode::KeyedRoot { cacheable: AncScope::Track, .. })
                    && data.anc == AncScope::Track
        )
    }));
    let keyed_hits = fixtures::run_plan(&provider, src, build_keyed_root_plan(true))?;
    let unkeyed_hits = fixtures::run_plan(&provider, src, build_keyed_root_plan(false))?;
    assert_eq!(keyed_hits, vec![(22, 23)]);
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

fn build_keyed_nested_plan(keyed: bool) -> MatchPlan {
    let (d_key, dn_cap, dn_tests) = if keyed {
        (
            fixtures::static_name_key(1, 0),
            CaptureMode::Operand(Count(1)),
            Vec::new(),
        )
    } else {
        (
            EdgeKey::Unkeyed,
            CaptureMode::Local,
            vec![fixtures::static_name_join(0)],
        )
    };
    let del_edge = fixtures::direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        d_key,
        fixtures::shape(
            K_DELETE,
            CaptureMode::Local,
            Vec::new(),
            vec![fixtures::direct_edge(
                Navigation::Field(FieldCode(F_TARGETS)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                fixtures::shape(K_NAME, dn_cap, dn_tests, Vec::new()),
            )],
        ),
    );
    fixtures::single_plan(
        fixtures::shape(
            K_MODULE,
            CaptureMode::Local,
            Vec::new(),
            vec![fixtures::import_alias_desc_edge(), del_edge],
        ),
        Vec::new(),
    )
}

#[test]
fn keyed_nested_descendant_handles_multi_target_and_duplicate_keys_with_parity()
-> Result<(), DirectTestError> {
    let src = b"imp x;imp y;imp z;del x,y;del y,y;";
    let provider = DescTestProvider {
        nodes: vec![
            harness::make_node(K_MODULE, 0, 0, 34, vec![1, 3, 5, 7, 10]),
            harness::make_node(K_IMPORT, 0, 0, 5, vec![2]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 4, 5, "x"),
            harness::make_node(K_IMPORT, 0, 6, 11, vec![4]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 10, 11, "y"),
            harness::make_node(K_IMPORT, 0, 12, 17, vec![6]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 16, 17, "z"),
            harness::make_node(K_DELETE, 0, 18, 25, vec![8, 9]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 22, 23, "x"),
            harness::make_leaf_node(K_NAME, F_TARGETS, 24, 25, "y"),
            harness::make_node(K_DELETE, 0, 26, 33, vec![11, 12]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 30, 31, "y"),
            harness::make_leaf_node(K_NAME, F_TARGETS, 32, 33, "y"),
        ],
        static_names: vec![
            None,
            None,
            Some("x"),
            None,
            Some("y"),
            None,
            Some("z"),
            None,
            Some("x"),
            Some("y"),
            None,
            Some("y"),
            Some("y"),
        ],
    };
    let compiler = compiler::factory::new(QuietKit);
    let keyed_prog = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[build_keyed_nested_plan(true)],
    )?;
    assert!(keyed_prog.body.clauses[0].vm.ops.iter().any(|op| {
        matches!(
            op,
            VmOp::DescendantAxis(data)
                if matches!(data.key_mode, SibKeyMode::KeyedNested { cacheable: AncScope::Track, .. })
        )
    }));
    let keyed_hits = fixtures::run_plan(&provider, src, build_keyed_nested_plan(true))?;
    let unkeyed_hits = fixtures::run_plan(&provider, src, build_keyed_nested_plan(false))?;
    assert_eq!(keyed_hits, vec![(4, 5), (10, 11)]);
    assert_eq!(keyed_hits, unkeyed_hits);
    Ok(())
}

fn build_reentrant_plan(keyed: bool, outer_seal: Seal) -> MatchPlan {
    let inner_not_exists = fixtures::direct_edge(
        Navigation::Descendant,
        Seal::Absent,
        if keyed {
            fixtures::static_name_key(3, 1)
        } else {
            EdgeKey::Unkeyed
        },
        fixtures::shape(
            K_NAME,
            if keyed {
                CaptureMode::Operand(Count(3))
            } else {
                CaptureMode::Local
            },
            vec![fixtures::static_name_join(1)],
            vec![fixtures::direct_edge(
                Navigation::Parent,
                Seal::Exists,
                EdgeKey::Unkeyed,
                fixtures::shape(K_DELETE, CaptureMode::Local, Vec::new(), Vec::new()),
            )],
        ),
    );
    let inner_alias = fixtures::direct_edge(
        Navigation::Descendant,
        Seal::Exists,
        EdgeKey::Unkeyed,
        fixtures::shape(
            K_ALIAS,
            CaptureMode::Operand(Count(2)),
            if keyed {
                Vec::new()
            } else {
                vec![fixtures::static_name_join(1)]
            },
            Vec::new(),
        ),
    );
    let root = fixtures::shape(
        K_MODULE,
        CaptureMode::Local,
        Vec::new(),
        vec![
            fixtures::direct_edge(
                Navigation::Field(FieldCode(F_NAMES)),
                Seal::Exists,
                EdgeKey::Unkeyed,
                fixtures::shape(
                    K_ALIAS,
                    CaptureMode::Operand(Count(1)),
                    Vec::new(),
                    Vec::new(),
                ),
            ),
            fixtures::direct_edge(
                Navigation::Descendant,
                outer_seal,
                if keyed {
                    fixtures::static_name_key(2, 1)
                } else {
                    EdgeKey::Unkeyed
                },
                fixtures::shape(
                    K_BLOCK,
                    CaptureMode::Project,
                    Vec::new(),
                    vec![inner_alias, inner_not_exists],
                ),
            ),
        ],
    );
    let conds = if keyed {
        Vec::new()
    } else {
        vec![MatchCondition {
            left: MatchValue::Read(Count(2), MatchProperty::Fact(SyntaxProperty::StaticName)),
            comparison: Comparison::Equal,
            right: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
        }]
    };
    fixtures::single_plan(root, conds)
}

#[test]
fn reentrant_nested_keyed_descendants_and_collect_last_match_unkeyed_parity()
-> Result<(), DirectTestError> {
    let src = b"a;b;{a;da};{a;xx};{b;bb};";
    let provider = DescTestProvider {
        nodes: vec![
            harness::make_node(K_MODULE, 0, 0, 25, vec![1, 2, 3, 8, 13]),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 0, 1, "a"),
            harness::make_leaf_node(K_ALIAS, F_NAMES, 2, 3, "b"),
            harness::make_node(K_BLOCK, 0, 4, 10, vec![4, 6]),
            harness::make_node(K_EXPR, 0, 5, 6, vec![5]),
            harness::make_leaf_node(K_ALIAS, F_TARGETS, 5, 6, "a"),
            harness::make_node(K_DELETE, 0, 7, 9, vec![7]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 8, 9, "a"),
            harness::make_node(K_BLOCK, 0, 11, 17, vec![9, 11]),
            harness::make_node(K_EXPR, 0, 12, 13, vec![10]),
            harness::make_leaf_node(K_ALIAS, F_TARGETS, 12, 13, "a"),
            harness::make_node(K_EXPR, 0, 14, 16, vec![12]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 15, 16, "x"),
            harness::make_node(K_BLOCK, 0, 18, 24, vec![14, 16]),
            harness::make_node(K_EXPR, 0, 19, 20, vec![15]),
            harness::make_leaf_node(K_ALIAS, F_TARGETS, 19, 20, "b"),
            harness::make_node(K_EXPR, 0, 21, 23, vec![17]),
            harness::make_leaf_node(K_NAME, F_TARGETS, 22, 23, "b"),
        ],
        static_names: vec![
            None,
            Some("a"),
            Some("b"),
            None,
            None,
            Some("a"),
            None,
            Some("a"),
            None,
            None,
            Some("a"),
            None,
            Some("x"),
            None,
            None,
            Some("b"),
            None,
            Some("b"),
        ],
    };
    for seal in [Seal::Exists, Seal::Last] {
        let keyed_hits = fixtures::run_plan(&provider, src, build_reentrant_plan(true, seal))?;
        let unkeyed_hits = fixtures::run_plan(&provider, src, build_reentrant_plan(false, seal))?;
        assert_eq!(keyed_hits, vec![(11, 17), (18, 24)]);
        assert_eq!(keyed_hits, unkeyed_hits);
    }
    Ok(())
}

#[test]
fn compiler_rejects_field_index_and_token_keyed_descendant_edges() {
    let compiler = compiler::factory::new(QuietKit);
    let make_invalid = |element: MatchElement, property: MatchProperty| {
        fixtures::single_plan(
            fixtures::shape(
                K_MODULE,
                CaptureMode::Project,
                Vec::new(),
                vec![fixtures::direct_edge(
                    Navigation::Descendant,
                    Seal::Exists,
                    EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property,
                    },
                    StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element,
                        kinds: vec![KindBits(K_NAME)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                )],
            ),
            Vec::new(),
        )
    };
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                harness::test_caps(),
                &[make_invalid(MatchElement::Node, MatchProperty::FieldIndex)]
            )
            .err(),
        Some(DirectCompileError::CyclicEdgeKey)
    );
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                harness::test_caps(),
                &[make_invalid(MatchElement::Token, MatchProperty::Text)]
            )
            .err(),
        Some(DirectCompileError::CyclicEdgeKey)
    );
}
