//! Laziness proofs for `apply_semantic_summary_screens`: proactive `semantic_summary()` calls
//! occur ONLY when a binding-root clause is active or EVERY admitted AST clause requires semantic
//! summary bits, keeping mixed AST packs strictly lazy.

#![cfg(test)]

use super::super::super::harness::fixtures::{self as harness, QuietKit};
use super::super::fixtures::{self, SemProvider};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_language::walk::concepts::syntax_tree::schema::FileSemanticSummary;
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_EMPTY;
use ryo_language::{BindingRootSupport, ProviderCapabilities, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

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
