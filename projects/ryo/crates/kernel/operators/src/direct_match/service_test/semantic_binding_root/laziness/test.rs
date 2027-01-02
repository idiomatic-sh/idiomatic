//! Laziness proofs for `apply_semantic_summary_screens`: proactive `semantic_summary()` calls
//! occur ONLY when a binding-root clause is active or EVERY admitted AST clause requires semantic
//! summary bits, keeping mixed AST packs strictly lazy.

#![cfg(test)]

use super::super::super::harness::fixtures::{self as harness, QuietKit};
use super::super::fixtures::{self, SemNode, SemProvider};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, FileSemanticSummary, KindMask, SEMANTIC_SUMMARY_EMPTY,
};
use ryo_language::{BindingRootSupport, KindBits, ProviderCapabilities, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, StructuralFactValue, StructuralTest};
use ryo_relations::description::types::WordText;

#[test]
fn semantic_summary_skips_all_semantic_pack_and_stays_lazy_for_mixed_pack() {
    let compiler = compiler::factory::new(QuietKit);
    let supported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Supported,
        ..harness::test_caps()
    };
    let (nodes, _) = fixtures::build_rich_semantic_tree();
    let source = vec![b'x'; 80];

    // 1. All-semantic non-binding-root pack (`FlowReachable == 0` only):
    //    `semantic_summary()` IS queried proactively so empty summary skips the entire preorder walk.
    let all_sem_plans = vec![fixtures::fact_num_plan(
        2,
        SyntaxProperty::FlowReachable,
        Comparison::Equal,
        0,
    )];
    let all_sem_prog = compiler
        .compile_with_capabilities(&[], supported_caps, &all_sem_plans)
        .expect("compile all-semantic non-binding-root pack");
    assert_eq!(all_sem_prog.body.binding_root_clauses.len(), 0);
    let prov_all_sem = SemProvider::new(
        nodes.clone(),
        FileSemanticSummary::Supported(SEMANTIC_SUMMARY_EMPTY),
        supported_caps,
    );
    let all_sem_hits =
        harness::run_screened(&prov_all_sem, &all_sem_prog, "clean.ts", &source).expect("run");
    assert_eq!(all_sem_hits, Vec::new());
    assert_eq!(
        prov_all_sem.summary_calls.get(),
        1,
        "all-semantic pack must probe semantic_summary proactively"
    );
    assert_eq!(
        prov_all_sem.preorder_runs.get(),
        0,
        "empty summary must skip preorder walk when all admitted AST clauses require semantic bits"
    );

    // 2. Mixed pack (non-binding-root semantic clause + plain non-semantic AST clause):
    //    Zero `binding_root_clauses` active AND at least one plain AST clause admitted =>
    //    `semantic_summary()` MUST NOT be called eagerly!
    let mixed_plans = vec![
        fixtures::fact_num_plan(2, SyntaxProperty::FlowReachable, Comparison::Equal, 0),
        fixtures::node_plan(3, Vec::new(), Vec::new(), Vec::new()),
    ];
    let mixed_prog = compiler
        .compile_with_capabilities(&[], supported_caps, &mixed_plans)
        .expect("compile mixed semantic + plain AST pack");
    assert_eq!(mixed_prog.body.binding_root_clauses.len(), 0);
    let prov_mixed = SemProvider::new(
        nodes,
        FileSemanticSummary::Supported(SEMANTIC_SUMMARY_EMPTY),
        supported_caps,
    );
    let mixed_hits =
        harness::run_screened(&prov_mixed, &mixed_prog, "mixed.ts", &source).expect("run");
    assert_eq!(
        prov_mixed.summary_calls.get(),
        0,
        "mixed pack without active binding-root clauses must NOT call semantic_summary eagerly"
    );
    assert_eq!(prov_mixed.preorder_runs.get(), 1);
    assert!(
        mixed_hits.iter().any(|hit| hit.rule.0 == 1),
        "plain non-semantic AST clause must still emit its hit"
    );
}

#[test]
fn zero_syntactic_match_file_triggers_zero_semantic_summary_and_semantic_calls() {
    let compiler = compiler::factory::new(QuietKit);
    let supported_caps = ProviderCapabilities {
        binding_root_axis: BindingRootSupport::Supported,
        ..harness::test_caps()
    };
    let plans = vec![
        // Rule 0: binding-root rule gated by a literal `"needle"` absent from the file.
        fixtures::node_plan(
            1,
            vec![
                StructuralTest::Source(WordText::from("needle")),
                StructuralTest::Fact {
                    property: SyntaxProperty::BindingReads,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Number(0.into()),
                },
            ],
            Vec::new(),
            Vec::new(),
        ),
        // Rule 1: non-binding-root semantic rule on kind 2 (marked absent by AbsentNodeMask).
        fixtures::fact_num_plan(2, SyntaxProperty::FlowReachable, Comparison::Equal, 0),
        // Rule 2: plain syntactic AST rule on kind 3 (present so the file IS parsed and walked).
        fixtures::node_plan(3, Vec::new(), Vec::new(), Vec::new()),
    ];
    let prog = compiler
        .compile_with_capabilities(&[], supported_caps, &plans)
        .expect("compile mixed binding-root + semantic + plain AST pack");
    assert_eq!(prog.body.binding_root_clauses.len(), 1);

    // Tree contains only root(0) -> plain(3); kind 1 and kind 2 are syntactically absent.
    let mut root = SemNode::base(0, 0, 20);
    root.children.push(1);
    let plain = SemNode::base(3, 0, 20);
    let mut absent = KindMask::EMPTY;
    absent.extend([KindBits(1), KindBits(2)]);
    let provider = SemProvider::new(
        vec![root, plain],
        FileSemanticSummary::Supported(SEMANTIC_SUMMARY_EMPTY),
        supported_caps,
    )
    .with_absent_nodes(AbsentNodeMask::Supported(absent));

    let source = b"plain_source_content";
    let hits = harness::run_screened(&provider, &prog, "clean.ts", source).expect("run");

    assert_eq!(
        provider.summary_calls.get(),
        0,
        "file with zero syntactic candidates for binding/semantic rules must trigger 0 semantic_summary calls"
    );
    assert!(
        provider.binding_calls.borrow().is_empty(),
        "file with zero syntactic candidates must trigger 0 binding_nodes calls"
    );
    assert_eq!(
        provider.fact_calls.get(),
        0,
        "file with zero syntactic candidates must trigger 0 semantic fact calls"
    );
    assert_eq!(
        provider.semantic_edge_calls.get(),
        0,
        "file with zero syntactic candidates must trigger 0 semantic_edge calls"
    );
    assert_eq!(provider.preorder_runs.get(), 1);
    assert_eq!(
        hits.len(),
        1,
        "plain syntactic AST rule must still emit its hit"
    );
    assert_eq!(hits[0].rule.0, 2);
}
