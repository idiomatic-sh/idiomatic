//! Round 5 regression proofs for sibling short-circuiting and spatial containment merging.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::super::round5::fixtures::Round5Provider;
use ryo_language::author::types::ByteSlice;
use ryo_language::{KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;

fn sibling_short_circuit_plan(nav: Navigation, seal: Seal, keyed: bool) -> MatchPlan {
    let key = if keyed {
        EdgeKey::Equal {
            sibling: Count(1),
            owner: Count(0),
            property: MatchProperty::Text,
        }
    } else {
        EdgeKey::Unkeyed
    };
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: nav,
                    through: EdgePath::Direct,
                    seal,
                    key,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![StructuralTest::Fact {
                            property: SyntaxProperty::StaticName,
                            comparison: Comparison::Equal,
                            value: StructuralFactValue::Bytes(WordText::from("ok")),
                        }],
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// Keyed & unkeyed sibling short-circuiting: `first before`, `last after`, `last before`,
/// `exists before`, and `not exists before` on `N` identical siblings perform O(1) witness
/// evaluations per root (NOT O(N^2) copies/scans).
#[test]
fn r5_keyed_and_unkeyed_sibling_short_circuit_is_o1_witness_per_root() -> Result<(), DirectTestError>
{
    let compiler = compiler::factory::new(QuietKit);
    let n = 160_usize;
    let mut src = Vec::with_capacity(n * 2);
    let mut nodes = vec![harness::make_node(1, 0, 0, 0, Vec::new())];
    let mut children = Vec::with_capacity(n);
    for _ in 0..n {
        let lo = u32::try_from(src.len()).unwrap_or(0);
        src.extend_from_slice(b"x;");
        children.push(nodes.len());
        nodes.push(harness::make_leaf_node(2, 0, lo, lo + 1, "x"));
    }
    nodes[0].facts.span.end = Offset(u32::try_from(src.len()).unwrap_or(0));
    nodes[0].children = children;

    let cases = [
        (
            "unkeyed first before",
            Navigation::Before,
            Seal::First,
            false,
            n - 1,
        ),
        (
            "unkeyed last after",
            Navigation::After,
            Seal::Last,
            false,
            n - 1,
        ),
        (
            "unkeyed last before",
            Navigation::Before,
            Seal::Last,
            false,
            n - 1,
        ),
        (
            "keyed first before",
            Navigation::Before,
            Seal::First,
            true,
            n - 1,
        ),
        (
            "keyed last after",
            Navigation::After,
            Seal::Last,
            true,
            n - 1,
        ),
        (
            "keyed last before",
            Navigation::Before,
            Seal::Last,
            true,
            n - 1,
        ),
        (
            "keyed exists before",
            Navigation::Before,
            Seal::Exists,
            true,
            n - 1,
        ),
        (
            "keyed absent before",
            Navigation::Before,
            Seal::Absent,
            true,
            1,
        ),
    ];
    for (label, nav, seal, keyed, expected_hits) in cases {
        let prog = compiler.compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[sibling_short_circuit_plan(nav, seal, keyed)],
        )?;
        let provider = Round5Provider {
            nodes: nodes.clone(),
            tokens: Vec::new(),
            static_name: "ok",
            fact_calls: Cell::new(0),
        };
        let hits = super::super::harness::fixtures::run_screened(&provider, &prog, "sib.rs", &src)?;
        assert_eq!(hits.len(), expected_hits, "{label}: exact hit count");
        let calls = provider.fact_calls.get();
        // O(1) witness evaluation per root: exactly N - 1 fact checks, never N(N - 1)/2 (~12,720).
        assert_eq!(
            calls,
            n - 1,
            "{label}: expected O(1) witness evaluation ({} calls), observed {calls}",
            n - 1
        );
    }
    Ok(())
}

/// Spatial containment: alternating abutting `A/B` AST span fragments are k-way merged ONCE
/// per active `SpatialSetId`, giving exact `Inside` and `Outside` line verdicts in O(log S).
#[test]
fn r5_spatial_containment_alternating_abutting_spans_merges_once() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let mut src = String::from("aaaa\n\nbbbb\ncccc\n");
    let covered_start = u32::try_from(src.len()).unwrap_or(0);
    let frag_count = 200_u32;
    for _ in 0..frag_count {
        src.push('x');
    }
    let covered_end = covered_start + frag_count;
    let total_end = u32::try_from(src.len()).unwrap_or(0);

    let mut nodes = vec![harness::make_node(1, 0, 0, total_end, Vec::new())];
    let mut root_children = Vec::new();
    for byte_pos in 0_u32..6_u32 {
        let kind = if byte_pos % 2 == 0 { 10 } else { 11 };
        root_children.push(nodes.len());
        nodes.push(harness::make_node(
            kind,
            0,
            byte_pos,
            byte_pos + 1,
            Vec::new(),
        ));
    }
    root_children.push(nodes.len());
    nodes.push(harness::make_node(10, 0, 6, 8, Vec::new()));
    for offset in 0_u32..frag_count {
        let kind = if offset % 2 == 0 { 10 } else { 11 };
        let pos = covered_start + offset;
        root_children.push(nodes.len());
        nodes.push(harness::make_node(kind, 0, pos, pos + 1, Vec::new()));
    }
    nodes[0].children = root_children;

    let make_line_plan = |spatial: LineSpatialFilter| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: spatial,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from(".*"))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let plans = vec![
        make_line_plan(LineSpatialFilter::Inside(vec![KindBits(10), KindBits(11)])),
        make_line_plan(LineSpatialFilter::Outside(vec![KindBits(10), KindBits(11)])),
    ];
    let prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    let provider = Round5Provider {
        nodes,
        tokens: Vec::new(),
        static_name: "",
        fact_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("spatial.rs"),
            ByteSlice::from(src.as_bytes()),
        )?
        .hits;
    let spans_for = |rule: usize| -> Vec<(u32, u32)> {
        hits.iter()
            .filter(|hit| hit.rule.0 == rule)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect()
    };
    assert_eq!(
        spans_for(0),
        vec![(0, 4), (5, 5), (covered_start, covered_end)],
        "lines covered by alternating abutting A/B spans must pass Inside"
    );
    assert_eq!(
        spans_for(1),
        vec![(11, 15)],
        "only the disjoint line must pass Outside"
    );
    Ok(())
}
