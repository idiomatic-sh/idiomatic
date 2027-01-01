//! Prior-extrema bounded-work and projection-sharing regression tests.

#![cfg(test)]

use super::super::super::super::concepts::compiler;
use super::super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::super::fixtures::{self as tree, CountingProvider};
use ryo_language::{FieldCode, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, Navigation, Seal,
};
use ryo_relations::table::types::Count;

#[test]
fn prior_extrema_do_not_displace_eight_equal_key_probes() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let mut plans = vec![tree::keyed_sibling_plan(); 8];
    plans.push(super::super::super::joins::fixtures::ordered_sibling_plan(
        Comparison::Greater,
        Seal::Exists,
    ));
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &plans)?;
    for n in [128, 512] {
        let (mut provider, src) = tree::build_keyed_sibling_tree(n);
        for (i, node) in provider.nodes.iter_mut().skip(2).enumerate() {
            node.fact_name = Some(format!("key{:04}", (n - i).max(2)));
        }
        let (hits, counts) = tree::execute_counted(&prog, &provider, "mixed.txt", &src)?;
        assert_eq!(hits.len(), n - 1 + 8);
        assert!(
            (8 * n..=36 * n).contains(&counts.total_fact_ops()),
            "n={n}, {counts:?}"
        );
    }
    Ok(())
}

#[test]
fn prior_extrema_only_decode_a_long_witness_once_per_operand() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let order = super::super::super::joins::fixtures::ordered_sibling_plan(
        Comparison::Greater,
        Seal::Exists,
    );
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &[order])?;
    let (mut provider, src) = tree::build_keyed_sibling_tree(1024);
    for (pos, node) in provider.nodes.iter_mut().skip(2).enumerate() {
        node.fact_name = Some(match pos {
            0 => "m".to_owned(),
            1 => "z".repeat(65_536),
            2 => "n".to_owned(),
            _ => "a".to_owned(),
        });
    }
    let (hits, counts) = tree::execute_counted(&prog, &provider, "witness.txt", &src)?;
    assert_eq!(hits.len(), 1022);
    assert!(
        (65_536..=2 * 65_536 + 2 * 1024).contains(&counts.fact_bytes),
        "{counts:?}"
    );
    Ok(())
}

#[test]
fn prior_extrema_shared_parent_with_nested_token_navigation() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    for count in [128_usize, 512] {
        let mut nodes = vec![harness::make_node(
            1,
            0,
            0,
            u32::try_from(count + 1).expect("small fixture length"),
            Vec::new(),
        )];
        for idx in 0..count {
            let start = u32::try_from(idx).expect("small fixture index");
            let slot = nodes.len();
            nodes[0].children.push(slot);
            nodes.push(harness::make_node(2, 0, start, start + 1, vec![slot + 1]));
            nodes.push(harness::make_leaf_node(4, 1, start, start + 1, "s"));
        }
        let last = nodes.len();
        nodes[0].children.push(last);
        let end = u32::try_from(count).expect("small fixture length");
        nodes.push(harness::make_leaf_node(3, 0, end, end + 1, "s"));
        let provider = CountingProvider::new(nodes);
        let prior = tree::match_node(
            2,
            vec![],
            vec![
                tree::edge(
                    Navigation::Field(FieldCode(1)),
                    Seal::Exists,
                    tree::match_node(4, vec![], vec![], CaptureMode::Operand(Count(1))),
                ),
                tree::edge(
                    Navigation::Prev,
                    Seal::Exists,
                    tree::match_node(2, vec![], vec![], CaptureMode::Local),
                ),
            ],
            CaptureMode::Local,
        );
        let lookup = tree::keyed_edge(
            Navigation::After,
            Seal::Count(Count(count - 1)),
            EdgeKey::Equal {
                sibling: Count(1),
                owner: Count(0),
                property: MatchProperty::Fact(SyntaxProperty::StaticName),
            },
            prior,
        );
        let rule = tree::plan(
            tree::match_node(3, vec![], vec![lookup], CaptureMode::Project),
            vec![],
        );
        let program = compiler.compile_with_capabilities(&[], harness::test_caps(), &[rule])?;
        let (hits, counts) =
            tree::execute_counted(&program, &provider, "nested.txt", &vec![b's'; count + 1])?;
        assert_eq!(hits.len(), 1, "{counts:?}");
        assert!(counts.tokens_calls < 10, "{counts:?}");
        assert!(counts.total_tree_ops() < 100 * count, "{counts:?}");
    }
    Ok(())
}

#[test]
fn prior_extrema_bound_rehash_after_cold_wide_groups() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let mut plans = vec![tree::keyed_sibling_plan(); 7];
    let mut lookup = tree::keyed_sibling_plan().first.root.edges.remove(0);
    lookup.target.kinds = vec![KindBits(5)];
    let parent = tree::match_node(4, vec![], vec![lookup], CaptureMode::Local);
    let edge = tree::edge(Navigation::Parent, Seal::Exists, parent);
    let hot = tree::plan(
        tree::match_node(6, vec![], vec![edge], CaptureMode::Project),
        vec![],
    );
    plans.extend([hot.clone(), hot]);
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &plans)?;
    for n in [128_usize, 512] {
        let (mut provider, mut src) = tree::build_keyed_sibling_tree(4 * n + 1);
        let nodes = &mut provider.nodes;
        let name = "k".repeat(n);
        let (start, end) = tree::push_bytes(&mut src, name.as_bytes());
        let group = nodes.len();
        nodes[0].children.push(group);
        nodes.push(harness::make_node(
            3,
            0,
            start,
            end,
            vec![group + 1, group + 2],
        ));
        nodes.push(harness::make_leaf_node(5, 0, start, end, &name));
        nodes.push(harness::make_node(
            4,
            0,
            end + 1,
            end + 1,
            Vec::with_capacity(n),
        ));
        for _ in 0..n {
            let (lo, hi) = tree::push_bytes(&mut src, b"c");
            let idx = nodes.len();
            nodes[group + 2].children.push(idx);
            nodes.push(harness::make_leaf_node(6, 0, lo, hi, "c"));
            for pos in [0, group, group + 2] {
                nodes[pos].facts.span.end = Offset(hi);
            }
        }
        let (hits, counts) = tree::execute_counted(&prog, &provider, "stale.txt", &src)?;
        assert!(hits.iter().all(|hit| hit.rule.0 < 7));
        assert!(
            (2 * n..=800 * n).contains(&counts.fact_bytes),
            "{n}: {counts:?}"
        );
    }
    Ok(())
}

#[test]
fn prior_extrema_late_long_operand_is_decoded_once() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let mut order = super::super::super::joins::fixtures::ordered_sibling_plan(
        Comparison::Greater,
        Seal::Exists,
    );
    order.first.root.kinds = vec![KindBits(3)];
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &[order])?;
    let (mut provider, mut src) = tree::build_keyed_sibling_tree(512);
    for (pos, node) in provider.nodes.iter_mut().skip(2).enumerate() {
        node.fact_name = Some(format!("key{pos:03}"));
    }
    let name = "z".repeat(65_536);
    let (lo, hi) = tree::push_bytes(&mut src, name.as_bytes());
    let idx = provider.nodes.len();
    provider.nodes[1].children.push(idx);
    provider
        .nodes
        .push(harness::make_leaf_node(3, 0, lo, hi, &name));
    provider.nodes[0].facts.span.end = Offset(hi);
    provider.nodes[1].facts.span.end = Offset(hi);
    let (hits, counts) = tree::execute_counted(&prog, &provider, "late.txt", &src)?;
    assert_eq!(hits.len(), 0);
    assert!(
        (65_536..=65_536 + 512 * 6).contains(&counts.fact_bytes),
        "{counts:?}"
    );
    Ok(())
}

#[test]
fn prior_extrema_price_only_projected_bytes() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let mut plans = Vec::new();
    let mut hot = tree::keyed_sibling_plan().first.root.edges.remove(0);
    hot.target.kinds = vec![KindBits(5)];
    let group = tree::match_node(4, vec![], vec![hot], CaptureMode::Local);
    let edge = tree::edge(Navigation::Parent, Seal::Exists, group);
    let mut expensive = tree::match_node(6, vec![], vec![edge], CaptureMode::Project);
    expensive.kinds = (6..=12).map(KindBits).collect();
    for kind_code in 6..=12 {
        let cheap = tree::keyed_sibling_plan().first.root.edges.remove(0);
        let outer = tree::match_node(3, vec![], vec![cheap], CaptureMode::Local);
        let up = tree::edge(Navigation::Parent, Seal::Exists, outer);
        let inner = tree::match_node(4, vec![], vec![up], CaptureMode::Local);
        let parent = tree::edge(Navigation::Parent, Seal::Exists, inner);
        plans.push(tree::plan(
            tree::match_node(kind_code, vec![], vec![parent], CaptureMode::Project),
            vec![],
        ));
    }
    plans.push(tree::plan(expensive.clone(), vec![]));
    plans.push(tree::plan(expensive, vec![]));
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &plans)?;
    for n in [128_usize, 512] {
        let mut src = vec![b'b'];
        src.resize(64 * n, b' ');
        let name = "k".repeat(n);
        let (lo, hi) = tree::push_bytes(&mut src, name.as_bytes());
        let mut nodes = vec![
            harness::make_node(1, 0, 0, hi, vec![1, 2]),
            harness::make_leaf_node(2, 0, 0, 1, "b"),
            harness::make_node(3, 0, lo, hi, vec![3, 4]),
            harness::make_leaf_node(5, 0, lo, hi, &name),
            harness::make_node(4, 0, hi + 1, hi + 1, Vec::with_capacity(n)),
        ];
        for kind_code in (6..=12).cycle().take(n) {
            let (start, end) = tree::push_bytes(&mut src, b"c");
            let idx = nodes.len();
            nodes[4].children.push(idx);
            nodes.push(harness::make_leaf_node(kind_code, 0, start, end, "c"));
            for group_idx in [0, 2, 4] {
                nodes[group_idx].facts.span.end = Offset(end);
            }
        }
        let (hits, counts) =
            tree::execute_counted(&prog, &CountingProvider::new(nodes), "padding.txt", &src)?;
        assert_eq!(hits.len(), 0);
        assert!(
            (2 * n..=32 * n).contains(&counts.fact_bytes),
            "{n}: {counts:?}"
        );
    }
    Ok(())
}

#[test]
fn prior_extrema_do_not_starve_nested_key_extraction() -> Result<(), DirectTestError> {
    let mut plans = vec![tree::keyed_sibling_plan(); 7];
    let mut lookup = tree::keyed_sibling_plan().first.root.edges.remove(0);
    let path = tree::edge(
        Navigation::Child,
        Seal::Exists,
        tree::match_node(7, vec![], vec![], CaptureMode::Operand(Count(1))),
    );
    lookup.target = tree::match_node(5, vec![], vec![path], CaptureMode::Local);
    let parent = tree::match_node(4, vec![], vec![lookup], CaptureMode::Local);
    let edge = tree::edge(Navigation::Parent, Seal::Exists, parent);
    let hot = tree::plan(
        tree::match_node(6, vec![], vec![edge], CaptureMode::Project),
        vec![],
    );
    plans.extend([hot.clone(), hot]);
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &plans,
    )?;
    for n in [128_usize, 512] {
        let (mut provider, mut src) = tree::build_keyed_sibling_tree(8 * n + 1);
        let nodes = &mut provider.nodes;
        let group = nodes.len();
        nodes[0].children.push(group);
        let start = u32::try_from(src.len()).expect("fixture fits");
        nodes.push(harness::make_node(
            3,
            0,
            start,
            start,
            vec![group + 1, group + 2 + n],
        ));
        for (kind, leaf) in [(5, 8), (4, 6)] {
            let idx = nodes.len();
            let lo = u32::try_from(src.len()).expect("fixture fits");
            nodes.push(harness::make_node(kind, 0, lo, lo, Vec::with_capacity(n)));
            for pos in 0..n {
                let target = kind == 5 && pos == n - 1;
                let name = if target { "k" } else { "c" };
                let (from, to) = tree::push_bytes(&mut src, name.as_bytes());
                let key = nodes.len();
                nodes[idx].children.push(key);
                nodes.push(harness::make_leaf_node(
                    if target { 7 } else { leaf },
                    0,
                    from,
                    to,
                    name,
                ));
                for at in [0, group, idx] {
                    nodes[at].facts.span.end = Offset(to);
                }
            }
        }
        let (hits, counts) = tree::execute_counted(&prog, &provider, "nested.txt", &src)?;
        assert!(hits.iter().all(|hit| hit.rule.0 < 7));
        assert!(
            (8 * n..=64 * n).contains(&(counts.node_calls + counts.node_kind_calls)),
            "{n}: {counts:?}"
        );
    }
    Ok(())
}

#[test]
fn prior_extrema_share_recency_across_views() -> Result<(), DirectTestError> {
    // Interleave full-token and node touches. Three wide outer lists must
    // remain hot even when eight narrow inner lists have displaced each other.
    let mut plans = Vec::new();
    for (range, nav) in [
        (3..10, Navigation::Prev),
        (3..6, Navigation::After),
        (10..14, Navigation::Prev),
    ] {
        for kind in range {
            let mut compare = super::super::super::joins::fixtures::ordered_sibling_plan(
                Comparison::Greater,
                Seal::Exists,
            )
            .first
            .root
            .edges
            .remove(0);
            compare.navigation = nav;
            let inner = tree::match_node(kind, vec![], vec![compare], CaptureMode::Local);
            let ancestor = tree::edge(Navigation::Ancestor, Seal::Exists, inner);
            plans.push(tree::plan(
                tree::match_node(14, vec![], vec![ancestor], CaptureMode::Project),
                vec![],
            ));
        }
    }
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &plans,
    )?;
    for n in [128_usize, 512] {
        let mut src = Vec::new();
        let mut nodes = Vec::new();
        let end = u32::try_from(8 * n + 16).expect("fixture fits");
        for kind in std::iter::once(1).chain(3..14) {
            let start = u32::try_from(src.len()).expect("fixture fits");
            let group = nodes.len();
            let width = if kind <= 4 || kind == 13 { n } else { 1 };
            let children = if kind == 13 { width } else { width + 1 };
            nodes.push(harness::make_node(
                kind,
                0,
                start,
                end,
                ((group + 1)..=(group + children)).collect(),
            ));
            let (child, key) = if kind == 13 { (14, "a") } else { (2, "z") };
            for _ in 0..width {
                let (lo, hi) = tree::push_bytes(&mut src, key.as_bytes());
                nodes.push(harness::make_leaf_node(child, 0, lo, hi, key));
            }
        }
        let (hits, counts) =
            tree::execute_counted(&prog, &CountingProvider::new(nodes), "views.txt", &src)?;
        assert_eq!(hits.len(), n * plans.len());
        assert!(counts.node_calls <= 128 * n, "{n}: {counts:?}");
    }
    Ok(())
}

#[test]
fn prior_extrema_share_decoded_projection_across_rules() -> Result<(), DirectTestError> {
    let mut plans = Vec::new();
    for comparison in [Comparison::Greater, Comparison::AtLeast] {
        let order =
            super::super::super::joins::fixtures::ordered_sibling_plan(comparison, Seal::Exists);
        plans.extend(vec![order; 64]);
    }
    for (idx, plan) in plans.iter_mut().enumerate() {
        let extra_kind = 3 + u16::try_from(idx).expect("fixture kinds fit");
        plan.first.root.edges[0]
            .target
            .kinds
            .push(KindBits(extra_kind));
    }
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &plans,
    )?;
    let mut src = Vec::new();
    let name = "z".repeat(65_536);
    let (lo, hi) = tree::push_bytes(&mut src, name.as_bytes());
    let (pos, end) = tree::push_bytes(&mut src, b"a");
    let provider = CountingProvider::new(vec![
        harness::make_node(1, 0, 0, end, vec![1, 2]),
        harness::make_leaf_node(2, 0, lo, hi, &name),
        harness::make_leaf_node(2, 0, pos, end, "a"),
    ]);
    let (hits, counts) = tree::execute_counted(&prog, &provider, "shared.txt", &src)?;
    assert_eq!(hits.len(), 128);
    assert_eq!(counts.fact_bytes, 65_536 + 128, "{counts:?}");
    Ok(())
}

#[test]
fn prior_extrema_keep_expensive_records_across_inner_lists() -> Result<(), DirectTestError> {
    let plan = super::super::super::joins::fixtures::ordered_sibling_plan(
        Comparison::Greater,
        Seal::Exists,
    );
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[plan],
    )?;
    for n in [12_usize, 48] {
        let mut src = Vec::new();
        let key = "z".repeat(64 * n * n);
        let (lo, hi) = tree::push_bytes(&mut src, key.as_bytes());
        let mut nodes = vec![
            harness::make_node(1, 0, lo, hi, vec![1]),
            harness::make_leaf_node(2, 0, lo, hi, &key),
        ];
        for _ in 0..n {
            let idx = nodes.len();
            nodes[0].children.push(idx);
            let (start, stop) = tree::push_bytes(&mut src, b"a");
            nodes.push(harness::make_leaf_node(2, 0, start, stop, "a"));
            for _ in 0_usize..10 {
                let group = nodes.len();
                nodes[idx].children.push(group);
                let begin = u32::try_from(src.len()).expect("fixture fits");
                nodes.push(harness::make_node(
                    3,
                    0,
                    begin,
                    begin,
                    Vec::with_capacity(n + 2),
                ));
                for pos in 0..(n + 2) {
                    let (from, to) = tree::push_bytes(&mut src, b"x");
                    let leaf = nodes.len();
                    nodes[group].children.push(leaf);
                    nodes.push(harness::make_leaf_node(
                        if pos == n + 1 { 2 } else { 4 },
                        0,
                        from,
                        to,
                        "x",
                    ));
                    for parent in [0, idx, group] {
                        nodes[parent].facts.span.end = Offset(to);
                    }
                }
            }
        }
        let (hits, counts) =
            tree::execute_counted(&prog, &CountingProvider::new(nodes), "large.txt", &src)?;
        assert_eq!(hits.len(), n);
        assert_eq!(counts.fact_bytes, key.len() + n, "{n}: {counts:?}");
    }
    Ok(())
}

#[test]
fn prior_extrema_share_historical_names_across_overlapping_projections()
-> Result<(), DirectTestError> {
    let mut plans = Vec::new();
    for (owner, kinds) in [
        (2, vec![KindBits(3)]),
        (4, vec![KindBits(2)]),
        (5, vec![KindBits(2), KindBits(3)]),
    ] {
        let mut plan = super::super::super::joins::fixtures::ordered_sibling_plan(
            Comparison::Greater,
            Seal::Exists,
        );
        plan.first.root.kinds = vec![KindBits(owner)];
        plan.first.root.edges[0].target.kinds = kinds;
        plans.push(plan);
    }
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &plans,
    )?;
    let mut src = Vec::new();
    let long = "m".repeat(65_536);
    let mut nodes = vec![harness::make_node(1, 0, 0, 0, Vec::new())];
    for (kind, name) in [(3, "o"), (2, long.as_str()), (2, "p"), (4, "true")]
        .into_iter()
        .chain(std::iter::repeat_n((5, "a"), 512))
    {
        let (begin, end) = tree::push_bytes(&mut src, name.as_bytes());
        let pos = nodes.len();
        nodes[0].children.push(pos);
        nodes[0].facts.span.end = Offset(end);
        nodes.push(harness::make_leaf_node(kind, 0, begin, end, name));
    }
    let (hits, counts) =
        tree::execute_counted(&prog, &CountingProvider::new(nodes), "overlap.txt", &src)?;
    assert_eq!(hits.len(), 513);
    assert_eq!(counts.fact_bytes, 2 * long.len() + 512 + 7, "{counts:?}");
    Ok(())
}
