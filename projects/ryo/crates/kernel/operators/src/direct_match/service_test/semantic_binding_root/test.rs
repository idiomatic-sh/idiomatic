//! Task 4d proofs: Tier 2B `FileSemanticSummary` + `BindingRoot` walk axis parity & dormancy.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::harness::fixtures::{self as harness, QuietKit};
use super::fixtures::{self, SemProvider};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SEMANTIC_SUMMARY_EMPTY, SemanticSummaryMask,
};
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_HAS_UNBOUND_NAME;
use ryo_language::walk::concepts::syntax_tree::schema::{BindingNodeFilter, FileSemanticSummary};
use ryo_language::{BindingRootSupport, KindBits, ProviderCapabilities, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, LineSpatialFilter, MatchCondition, MatchElement,
    MatchPlan, MatchProperty, MatchValue, Navigation, OrBranches, Seal, StructuralEdge,
    StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

fn binding_state_plan(state: &str) -> MatchPlan {
    fixtures::node_plan(
        1,
        vec![StructuralTest::Fact {
            property: SyntaxProperty::BindingState,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Bytes(WordText::from(state.to_owned())),
        }],
        Vec::new(),
        Vec::new(),
    )
}

fn shadowed_edge(seal: Seal) -> StructuralEdge {
    StructuralEdge {
        navigation: Navigation::Shadowed,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(1)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    }
}

fn shadowed_plan() -> MatchPlan {
    fixtures::node_plan(1, Vec::new(), vec![shadowed_edge(Seal::Exists)], Vec::new())
}

fn write_without_read_plan() -> MatchPlan {
    fixtures::node_plan(
        1,
        vec![
            StructuralTest::Fact {
                property: SyntaxProperty::BindingWrites,
                comparison: Comparison::Greater,
                value: StructuralFactValue::Number(0.into()),
            },
            StructuralTest::Fact {
                property: SyntaxProperty::BindingReads,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Number(0.into()),
            },
        ],
        Vec::new(),
        Vec::new(),
    )
}

fn build_all_semantic_plans() -> Vec<MatchPlan> {
    // Rules 0..7 cover all 7 BindingNodeFilter variants; rules 7..9 cover FlowReachable & FlowImplicitReturn.
    let mut plans = vec![
        fixtures::fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 0),
        fixtures::fact_num_plan(1, SyntaxProperty::BindingValueReads, Comparison::Equal, 0),
        fixtures::fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 1),
        binding_state_plan("unbound"),
        binding_state_plan("alternative-declarations"),
        shadowed_plan(),
        write_without_read_plan(),
        fixtures::fact_num_plan(2, SyntaxProperty::FlowReachable, Comparison::Equal, 0),
        fixtures::fact_num_plan(3, SyntaxProperty::FlowImplicitReturn, Comparison::Equal, 1),
    ];
    // Rule 9: disjunctive `or(...)` must NOT set `required_semantic` (soundness check).
    plans.push(fixtures::node_plan(
        1,
        Vec::new(),
        Vec::new(),
        vec![OrBranches(vec![
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::BindingReads)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(0.into()),
            }],
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::BindingReads)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(2.into()),
            }],
        ])],
    ));
    // Rule 10: negated `Seal::Absent` on Shadowed must NOT require HAS_SHADOWED_BINDING.
    plans.push(fixtures::node_plan(
        1,
        Vec::new(),
        vec![shadowed_edge(Seal::Absent)],
        Vec::new(),
    ));
    plans
}

#[test]
fn tier2b_semantic_summary_and_binding_root_parity_across_all_filters_and_flags() {
    let compiler = compiler::factory::new(QuietKit);
    let plans = build_all_semantic_plans();
    let (nodes, full_mask) = fixtures::build_rich_semantic_tree();
    let source = vec![b'x'; 80];

    let supported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Supported,
        ..harness::test_caps()
    };
    let unsupported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Unsupported,
        ..harness::test_caps()
    };

    let prog_supported = compiler
        .compile_with_capabilities(&[], supported_caps, &plans)
        .expect("compile supported Tier 2B pack");
    let prog_unsupported = compiler
        .compile_with_capabilities(&[], unsupported_caps, &plans)
        .expect("compile unsupported baseline pack");

    // Verify all 7 binding-root plans classified onto binding_root_clauses, and `or`/`not` did not set required_semantic.
    assert_eq!(prog_supported.body.binding_root_clauses.len(), 7);
    assert_eq!(prog_unsupported.body.binding_root_clauses.len(), 0);
    assert_eq!(prog_supported.body.clauses.len(), 11);
    let or_clause = prog_supported
        .body
        .clauses
        .iter()
        .find(|clause| clause.rule.0 == 9)
        .expect("rule 9 or-clause compiled");
    let neg_clause = prog_supported
        .body
        .clauses
        .iter()
        .find(|clause| clause.rule.0 == 10)
        .expect("rule 10 negated-clause compiled");
    assert_eq!(
        or_clause.required_semantic, SEMANTIC_SUMMARY_EMPTY,
        "disjunctive or(...) clause must keep empty required_semantic"
    );
    assert_eq!(
        neg_clause.required_semantic, SEMANTIC_SUMMARY_EMPTY,
        "negated Seal::Absent clause must keep empty required_semantic"
    );

    let indexed_provider = SemProvider::new(
        nodes.clone(),
        FileSemanticSummary::Supported(full_mask),
        supported_caps,
    );
    let baseline_provider =
        SemProvider::new(nodes, FileSemanticSummary::Unsupported, unsupported_caps);

    let mut hits_supported: Vec<(usize, u32, u32)> =
        harness::run_screened(&indexed_provider, &prog_supported, "sem.rs", &source)
            .expect("supported run")
            .into_iter()
            .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
            .collect();
    let mut hits_unsupported: Vec<(usize, u32, u32)> =
        harness::run_screened(&baseline_provider, &prog_unsupported, "sem.rs", &source)
            .expect("unsupported run")
            .into_iter()
            .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
            .collect();
    hits_supported.sort_unstable();
    hits_unsupported.sort_unstable();

    assert_eq!(
        hits_supported, hits_unsupported,
        "100% differential parity between Tier 2B (BindingRoot + SemanticSummary) and baseline preorder walk"
    );
    // Sanity check every rule 0..=10 produced at least one hit so none were trivially vacuous.
    for rule_idx in 0_usize..=10_usize {
        assert!(
            hits_supported.iter().any(|&(rule, _, _)| rule == rule_idx),
            "rule {rule_idx} must produce at least one hit in the parity fixture"
        );
    }
}

#[test]
fn tier2b_empty_summary_and_binding_root_only_pack_skip_preorder_walk() {
    let compiler = compiler::factory::new(QuietKit);
    let supported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Supported,
        ..harness::test_caps()
    };
    // Pack containing ONLY the 7 binding-root clauses (zero non-binding-root preorder clauses).
    let binding_only_plans = vec![
        fixtures::fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 0),
        fixtures::fact_num_plan(1, SyntaxProperty::BindingValueReads, Comparison::Equal, 0),
        fixtures::fact_num_plan(1, SyntaxProperty::BindingReads, Comparison::Equal, 1),
        binding_state_plan("unbound"),
        binding_state_plan("alternative-declarations"),
        shadowed_plan(),
        write_without_read_plan(),
    ];
    let prog = compiler
        .compile_with_capabilities(&[], supported_caps, &binding_only_plans)
        .expect("compile binding-root-only pack");
    let (nodes, _) = fixtures::build_rich_semantic_tree();
    let source = vec![b'x'; 80];

    // 1. Empty semantic summary prunes ALL 7 clauses => ZERO preorder walk AND ZERO binding_nodes calls!
    let prov_empty = SemProvider::new(
        nodes.clone(),
        FileSemanticSummary::Supported(SEMANTIC_SUMMARY_EMPTY),
        supported_caps,
    );
    let empty_hits = harness::run_screened(&prov_empty, &prog, "clean.rs", &source).expect("run");
    assert_eq!(empty_hits, Vec::new());
    assert_eq!(
        prov_empty.preorder_runs.get(),
        0,
        "empty SemanticSummaryMask must skip preorder AST walk completely"
    );
    assert_eq!(
        prov_empty.binding_calls.borrow().len(),
        0,
        "empty SemanticSummaryMask must make zero binding_nodes calls"
    );

    // 2. Partial summary with ONLY HAS_UNBOUND_NAME + HAS_SHADOWED_BINDING => ZERO preorder walk,
    //    and binding_nodes is called ONCE for Unbound and ONCE for Shadowed ONLY!
    let partial_mask = SemanticSummaryMask(
        SEMANTIC_SUMMARY_EMPTY.0
            | SEMANTIC_SUMMARY_HAS_UNBOUND_NAME.0
            | SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0,
    );
    let prov_partial = SemProvider::new(
        nodes,
        FileSemanticSummary::Supported(partial_mask),
        supported_caps,
    );
    let partial_hits =
        harness::run_screened(&prov_partial, &prog, "partial.rs", &source).expect("run");
    let got_rules: Vec<usize> = partial_hits.iter().map(|hit| hit.rule.0).collect();
    assert_eq!(got_rules, vec![3, 5]);
    assert_eq!(
        prov_partial.preorder_runs.get(),
        0,
        "binding-root-only pack must bypass preorder AST walk completely"
    );
    let calls = prov_partial.binding_calls.borrow().clone();
    assert_eq!(
        calls,
        vec![BindingNodeFilter::Shadowed, BindingNodeFilter::Unbound],
        "binding_nodes must be called AT MOST ONCE per active needed filter only"
    );
}
