//! Deep-tree (`D = 128`) and deterministic randomized wide+deep tree fuzzer bounded-work tests.

#![cfg(test)]

use super::super::super::super::concepts::compiler;
use super::super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::super::fixtures::{self as bw_fixtures, CountingProvider, SplitMix64};
use ryo_language::{FieldCode, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchPlan, MatchProperty, MatchValue,
    Navigation, Seal, StructuralFactValue, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

/// Build a deep chain of `depth` nested `kind=1` nodes, each holding `func(field=1, kind=2)` and `leaf(kind=3)`.
fn build_deep_chain_tree(depth: usize) -> (CountingProvider, Vec<u8>) {
    let mut src = Vec::with_capacity(depth * 12_usize);
    let mut nodes = vec![harness::make_node(
        0_u16,
        0_u16,
        0_u32,
        0_u32,
        vec![1_usize],
    )];
    for level in 0_usize..depth {
        let cur = nodes.len();
        let func_idx = cur + 1_usize;
        let leaf_idx = cur + 2_usize;
        let next_idx = cur + 3_usize;
        let fname = if level.is_multiple_of(4_usize) {
            "guard"
        } else {
            "other"
        };
        let (fn_start, fn_end) = bw_fixtures::push_bytes(&mut src, fname.as_bytes());
        let (lf_start, lf_end) = bw_fixtures::push_bytes(&mut src, b"leaf");
        let mut kids = vec![func_idx, leaf_idx];
        if level + 1_usize < depth {
            kids.push(next_idx);
        }
        nodes.push(harness::make_node(1_u16, 0_u16, fn_start, lf_end, kids));
        nodes.push(harness::make_leaf_node(
            2_u16, 1_u16, fn_start, fn_end, fname,
        ));
        nodes.push(harness::make_leaf_node(
            3_u16, 0_u16, lf_start, lf_end, "leaf",
        ));
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    (CountingProvider::new(nodes), src)
}

#[test]
fn deep_tree_depth_128_stays_linear() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let plans = vec![
        bw_fixtures::plan(
            bw_fixtures::match_node(
                3_u16,
                Vec::new(),
                vec![bw_fixtures::edge(
                    Navigation::Parent,
                    Seal::Exists,
                    bw_fixtures::match_node(
                        1_u16,
                        Vec::new(),
                        vec![bw_fixtures::edge(
                            Navigation::Field(FieldCode(1_u16)),
                            Seal::Exists,
                            bw_fixtures::match_node(
                                2_u16,
                                vec![StructuralTest::Fact {
                                    property: SyntaxProperty::StaticName,
                                    comparison: Comparison::Equal,
                                    value: StructuralFactValue::Bytes(WordText::from("guard")),
                                }],
                                Vec::new(),
                                CaptureMode::Local,
                            ),
                        )],
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
        ),
        bw_fixtures::plan(
            bw_fixtures::match_node(
                1_u16,
                Vec::new(),
                vec![bw_fixtures::edge(
                    Navigation::Child,
                    Seal::Absent,
                    bw_fixtures::match_node(9_u16, Vec::new(), Vec::new(), CaptureMode::Local),
                )],
                CaptureMode::Project,
            ),
            vec![
                MatchCondition {
                    left: MatchValue::ChildCount(Count(0_usize), vec![KindBits(3_u16)]),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::AncestorCount(Count(0_usize), vec![KindBits(1_u16)]),
                    comparison: Comparison::AtLeast,
                    right: MatchValue::Number(1_i64.into()),
                },
            ],
        ),
    ];
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    let (prov_32, src_32) = build_deep_chain_tree(32_usize);
    let (prov_128, src_128) = build_deep_chain_tree(128_usize);
    let (hits_32, cnt_32) = bw_fixtures::execute_counted(&prog, &prov_32, "deep.rs", &src_32)?;
    let (hits_128, cnt_128) = bw_fixtures::execute_counted(&prog, &prov_128, "deep.rs", &src_128)?;
    assert_eq!(hits_32.len(), 8_usize + 31_usize, "D=32 expected hits");
    assert_eq!(hits_128.len(), 32_usize + 127_usize, "D=128 expected hits");
    let ratio = bw_fixtures::ratio_f64(cnt_128.total_tree_ops(), cnt_32.total_tree_ops());
    let ops_per_node = bw_fixtures::ratio_f64(cnt_128.total_tree_ops(), prov_128.nodes.len());
    bw_fixtures::report_line(&format!(
        "[bounded_work] 6B deep_tree(D=128/32): work={}/{} ({ratio:.2}x), ops/node={ops_per_node:.2}",
        cnt_128.total_tree_ops(),
        cnt_32.total_tree_ops(),
    ));
    assert!(
        ratio <= 5.0_f64,
        "deep tree D=128/32 ratio {ratio:.2}x exceeded 5.0x"
    );
    assert!(
        cnt_128.total_tree_ops() <= 60_usize * prov_128.nodes.len(),
        "deep tree D=128 ops/node {ops_per_node:.2} exceeded 60"
    );
    Ok(())
}

/// Generate a deterministic seeded wide+deep tree of `200..=600` nodes.
fn generate_random_tree(seed: u64) -> (CountingProvider, Vec<u8>) {
    let mut rng = SplitMix64::new(seed);
    let target_nodes = 200_usize + rng.next_usize(401_usize);
    let mut src = Vec::with_capacity(target_nodes * 8_usize);
    let mut nodes = vec![harness::make_node(0_u16, 0_u16, 0_u32, 0_u32, Vec::new())];
    let mut containers = vec![0_usize];
    let mut single_f1_used = vec![false];
    let mut single_f2_used = vec![false];
    let name_pool = [
        "alpha", "beta", "gamma", "delta", "eps", "zeta", "eta", "theta",
    ];

    while nodes.len() < target_nodes {
        let parent_pos = rng.next_usize(containers.len());
        let parent_idx = containers[parent_pos];
        let remaining = target_nodes - nodes.len();
        let fanout = (1_usize + rng.next_usize(12_usize)).min(remaining);
        for _ in 0_usize..fanout {
            let is_container = rng.next_usize(4_usize) == 0_usize;
            let kind = if is_container {
                u16::try_from(1_usize + rng.next_usize(2_usize)).unwrap_or(1_u16)
            } else {
                u16::try_from(3_usize + rng.next_usize(4_usize)).unwrap_or(3_u16)
            };
            let field = if !single_f1_used[parent_idx] && rng.next_usize(3_usize) == 0_usize {
                single_f1_used[parent_idx] = true;
                1_u16
            } else if !single_f2_used[parent_idx] && rng.next_usize(3_usize) == 0_usize {
                single_f2_used[parent_idx] = true;
                2_u16
            } else if rng.next_usize(2_usize) == 0_usize {
                3_u16
            } else {
                0_u16
            };
            let name = if rng.next_usize(3_usize) == 0_usize {
                format!("u_{}", nodes.len())
            } else {
                String::from(name_pool[rng.next_usize(name_pool.len())])
            };
            let (start, end) = bw_fixtures::push_bytes(&mut src, name.as_bytes());
            let new_idx = nodes.len();
            nodes.push(harness::make_leaf_node(kind, field, start, end, &name));
            single_f1_used.push(false);
            single_f2_used.push(false);
            nodes[parent_idx].children.push(new_idx);
            if is_container {
                containers.push(new_idx);
            }
        }
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0_u32);
    nodes[0_usize].facts.span.end = Offset(total_end);
    (CountingProvider::new(nodes), src)
}

/// Build `Parent`, `Child`, single/multi `Field`, `NotExists`, and `KeyedSibling` fuzzer plans.
fn build_structural_fuzzer_plans(plans: &mut Vec<MatchPlan>) {
    // 1. Parent + single-valued Field(1).
    plans.push(bw_fixtures::plan(
        bw_fixtures::match_node(
            3_u16,
            Vec::new(),
            vec![bw_fixtures::edge(
                Navigation::Parent,
                Seal::Exists,
                bw_fixtures::match_node(
                    1_u16,
                    Vec::new(),
                    vec![bw_fixtures::edge(
                        Navigation::Field(FieldCode(1_u16)),
                        Seal::Exists,
                        bw_fixtures::match_node(
                            4_u16,
                            vec![StructuralTest::Fact {
                                property: SyntaxProperty::StaticName,
                                comparison: Comparison::Equal,
                                value: StructuralFactValue::Bytes(WordText::from("alpha")),
                            }],
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    )],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    ));
    // 2. Child (`ChildKind`) across 4 target kinds.
    for child_kind in [3_u16, 4_u16, 5_u16, 6_u16] {
        plans.push(bw_fixtures::plan(
            bw_fixtures::match_node(
                1_u16,
                Vec::new(),
                vec![bw_fixtures::edge(
                    Navigation::Child,
                    Seal::Exists,
                    bw_fixtures::match_node(child_kind, Vec::new(), Vec::new(), CaptureMode::Local),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
        ));
    }
    // 3. Single-valued Field(2), multi-valued Field(3), and NotExists on Child(6).
    for (nav, seal, target_kind) in [
        (Navigation::Field(FieldCode(2_u16)), Seal::Exists, 4_u16),
        (Navigation::Field(FieldCode(3_u16)), Seal::Exists, 5_u16),
        (Navigation::Child, Seal::Absent, 6_u16),
    ] {
        plans.push(bw_fixtures::plan(
            bw_fixtures::match_node(
                2_u16,
                Vec::new(),
                vec![bw_fixtures::edge(
                    nav,
                    seal,
                    bw_fixtures::match_node(
                        target_kind,
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
        ));
    }
    // 4. KeyedSibling (`After` + `=` on StaticName).
    plans.push(bw_fixtures::plan(
        bw_fixtures::match_node(
            4_u16,
            Vec::new(),
            vec![bw_fixtures::keyed_edge(
                Navigation::After,
                Seal::Exists,
                EdgeKey::Equal {
                    sibling: Count(1_usize),
                    owner: Count(0_usize),
                    property: MatchProperty::Fact(SyntaxProperty::StaticName),
                },
                bw_fixtures::match_node(
                    4_u16,
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Operand(Count(1_usize)),
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    ));
}

/// Build `Split(StaticName)`, `Split(Text)`, and `Count` fuzzer plans.
fn build_split_and_count_fuzzer_plans(plans: &mut Vec<MatchPlan>) {
    for kw in ["alpha", "beta", "gamma", "delta"] {
        plans.push(bw_fixtures::plan(
            bw_fixtures::match_node(
                5_u16,
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from(kw)),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        ));
        plans.push(bw_fixtures::plan(
            bw_fixtures::match_node(
                6_u16,
                vec![StructuralTest::Source(WordText::from(kw))],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
        ));
    }
    plans.push(bw_fixtures::plan(
        bw_fixtures::match_node(1_u16, Vec::new(), Vec::new(), CaptureMode::Project),
        vec![
            MatchCondition {
                left: MatchValue::ChildCount(Count(0_usize), vec![KindBits(3_u16)]),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(2_i64.into()),
            },
            MatchCondition {
                left: MatchValue::AncestorCount(Count(0_usize), vec![KindBits(1_u16)]),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(1_i64.into()),
            },
        ],
    ));
}

#[test]
fn deterministic_randomized_wide_and_deep_tree_fuzzer() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY | FieldCode(3_u16),
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let mut plans = Vec::new();
    build_structural_fuzzer_plans(&mut plans);
    build_split_and_count_fuzzer_plans(&mut plans);
    let prog = compiler.compile_with_capabilities(&[], caps, &plans)?;

    let mut max_ops_per_node = 0.0_f64;
    let mut total_hits = 0_usize;
    for seed in 0_u64..20_u64 {
        let (provider, src) = generate_random_tree(seed);
        let node_count = provider.nodes.len();
        let (hits_first, cnt_first) =
            bw_fixtures::execute_counted(&prog, &provider, "fuzz.rs", &src)?;
        let (hits_second, cnt_second) =
            bw_fixtures::execute_counted(&prog, &provider, "fuzz.rs", &src)?;
        assert_eq!(
            hits_first, hits_second,
            "seed {seed} must produce identical deterministic hits"
        );
        assert_eq!(
            cnt_first, cnt_second,
            "seed {seed} must produce identical deterministic tree-op counts"
        );
        let ops = cnt_first.total_tree_ops();
        let ops_per_node = bw_fixtures::ratio_f64(ops, node_count);
        if ops_per_node > max_ops_per_node {
            max_ops_per_node = ops_per_node;
        }
        total_hits += hits_first.len();
        assert!(
            ops <= 60_usize * node_count,
            "seed {seed}: total_tree_ops {ops} exceeded 60 * {node_count} ({ops_per_node:.2} ops/node)"
        );
    }
    bw_fixtures::report_line(&format!(
        "[bounded_work] 7 random_fuzzer(20 trees): max_ops/node={max_ops_per_node:.2} (limit 60), total_hits={total_hits}",
    ));
    Ok(())
}
