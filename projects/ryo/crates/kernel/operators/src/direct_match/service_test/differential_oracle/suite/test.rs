//! Fast (`< 2s`) reusable in-process differential oracle test suite and `assert_programs_equivalent`.
//!
//! Upcoming compiler passes (Tier 3 Fused Decision-DAG, Tier 2A Root Inversion) can plug directly
//! into [`assert_programs_equivalent`] over [`corpus::build_adversarial_corpus`] to assert
//! bit-for-bit identical sorted [`DirectHit`] vectors across deep nesting, wide siblings,
//! overlapping/identical spans, mixed tokens/nodes, and all structural axes/seals.

#![cfg(test)]

use super::super::super::super::concepts::compiler;
use super::super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::super::concepts::vm_trie::schema::TrieNode;
use super::super::super::super::schema::{DirectHit, DirectProgram, RuleOrdinal};
use super::super::super::harness::fixtures::{DirectTestError, QuietKit};
use super::super::corpus::fixtures::{self as corpus, K_BLOCK, K_IDENT};
use super::super::plans::fixtures as plans;
use super::fixtures::{self, ReferenceTree};
use ryo_language::{KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchExtent, MatchProperty, MatchValue, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

#[test]
fn differential_screened_vs_unscreened() -> Result<(), DirectTestError> {
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let screened_plans = plans::all_screened_pack();

    // Add an unscreened clause on absent kind 999 so `prog_pruned` switches from
    // `AllScreenedPack` to `UnscreenedPack` + `UnscreenedPackPruner` while emitting 0 extra hits.
    let mut unscreened_pack = screened_plans.clone();
    unscreened_pack.push(plans::plan(
        plans::node(
            vec![KindBits(999)],
            Vec::new(),
            Vec::new(),
            CaptureMode::Project,
        ),
        Vec::new(),
        MatchExtent::Single,
    ));

    let compiler_svc = compiler::factory::new(QuietKit);
    let prog_screened = compiler_svc.compile_with_capabilities(
        &grammar,
        fixtures::verbatim_caps(),
        &screened_plans,
    )?;
    let prog_pruned = compiler_svc.compile_with_capabilities(
        &grammar,
        fixtures::verbatim_caps(),
        &unscreened_pack,
    )?;
    let prog_normalized = compiler_svc.compile_with_capabilities(
        &grammar,
        fixtures::normalized_caps(),
        &screened_plans,
    )?;

    assert!(
        prog_screened.profile.screen_summary.screened_clauses.0 == screened_plans.len(),
        "baseline pack must be fully screened"
    );
    assert!(
        prog_pruned.profile.screen_summary.unscreened_clauses.0 >= 1,
        "unscreened pack variant must exercise UnscreenedPack policy"
    );

    let sum_pruned =
        fixtures::assert_programs_equivalent(&prog_screened, &prog_pruned, &corpus_cases)?;
    let sum_norm =
        fixtures::assert_programs_equivalent(&prog_screened, &prog_normalized, &corpus_cases)?;
    assert!(
        sum_pruned.total_hits.0 > 0,
        "differential screened oracle must be non-vacuous"
    );
    assert_eq!(sum_pruned, sum_norm);
    Ok(())
}

#[test]
fn differential_grammar_pruned_and_decision_daged_vs_isolated() -> Result<(), DirectTestError> {
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let pack = plans::comprehensive_pack();
    let compiler_svc = compiler::factory::new(QuietKit);

    let prog_grammar =
        compiler_svc.compile_with_capabilities(&grammar, fixtures::verbatim_caps(), &pack)?;
    let prog_no_grammar =
        compiler_svc.compile_with_capabilities(&[], fixtures::verbatim_caps(), &pack)?;
    let sum_grammar =
        fixtures::assert_programs_equivalent(&prog_grammar, &prog_no_grammar, &corpus_cases)?;
    assert!(
        sum_grammar.total_hits.0 > 0,
        "comprehensive pack must produce hits"
    );

    // Compile each rule in complete isolation (no multi-rule dispatch trie fusion) and compare
    // the union of isolated rule hits bit-for-bit against the fused multi-rule `DispatchTrie` pack.
    let isolated_progs: Vec<DirectProgram> = pack
        .iter()
        .map(|single| {
            compiler_svc.compile_with_capabilities(
                &[],
                fixtures::normalized_caps(),
                std::slice::from_ref(single),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    for case in &corpus_cases {
        let fused_hits = fixtures::execute_sorted(&prog_grammar, case)?;
        let mut isolated_union = Vec::with_capacity(fused_hits.len());
        for (rule_idx, single_prog) in isolated_progs.iter().enumerate() {
            for mut hit in fixtures::execute_sorted(single_prog, case)? {
                hit.rule = RuleOrdinal(rule_idx);
                isolated_union.push(hit);
            }
        }
        isolated_union.sort_unstable();
        assert_eq!(
            fused_hits, isolated_union,
            "fused DispatchTrie pack diverged from isolated single-rule execution on `{}`",
            case.name
        );
    }
    Ok(())
}

#[test]
fn differential_keyed_vs_unkeyed_joins() -> Result<(), DirectTestError> {
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let (keyed_plans, unkeyed_plans) = plans::keyed_vs_unkeyed_pair();
    let compiler_svc = compiler::factory::new(QuietKit);

    let prog_keyed = compiler_svc.compile_with_capabilities(
        &grammar,
        fixtures::verbatim_caps(),
        &keyed_plans,
    )?;
    let prog_unkeyed = compiler_svc.compile_with_capabilities(
        &grammar,
        fixtures::verbatim_caps(),
        &unkeyed_plans,
    )?;
    let summary = fixtures::assert_programs_equivalent(&prog_keyed, &prog_unkeyed, &corpus_cases)?;
    assert!(
        summary.total_hits.0 > 0,
        "keyed vs unkeyed joins must produce hits"
    );
    Ok(())
}

#[test]
fn differential_root_inversion_and_edge_rewrites() -> Result<(), DirectTestError> {
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let (plans_a, plans_b) = plans::root_inversion_and_rewrite_pair();
    let compiler_svc = compiler::factory::new(QuietKit);

    let prog_a =
        compiler_svc.compile_with_capabilities(&grammar, fixtures::verbatim_caps(), &plans_a)?;
    let prog_b =
        compiler_svc.compile_with_capabilities(&grammar, fixtures::verbatim_caps(), &plans_b)?;
    let summary = fixtures::assert_programs_equivalent(&prog_a, &prog_b, &corpus_cases)?;
    assert!(
        summary.total_hits.0 > 0,
        "root inversion & edge rewrites must produce hits"
    );
    Ok(())
}

#[test]
fn differential_against_independent_reference_oracle() -> Result<(), DirectTestError> {
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let oracle_plans = fixtures::build_reference_oracle_plans();
    let compiler_svc = compiler::factory::new(QuietKit);
    let program = compiler_svc.compile_with_capabilities(
        &grammar,
        fixtures::verbatim_caps(),
        &oracle_plans,
    )?;
    let mut total_verified = 0_usize;

    for case in &corpus_cases {
        let actual = fixtures::execute_sorted(&program, case)?;
        let expected = fixtures::eval_reference_case(&case.provider);
        assert_eq!(
            actual, expected,
            "independent reference oracle diverged on `{}`",
            case.name
        );
        total_verified += actual.len();
    }
    assert!(
        total_verified > 0,
        "independent reference oracle must verify non-zero hits"
    );
    Ok(())
}

#[test]
fn differential_fused_decision_dag_direct_and_resume_vs_plain_matcher()
-> Result<(), DirectTestError> {
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let base_count = plans::comprehensive_pack().len();
    let dag_plans = fixtures::build_dag_differential_plans();

    let compiler_svc = compiler::factory::new(QuietKit);
    let prog_dag =
        compiler_svc.compile_with_capabilities(&grammar, fixtures::verbatim_caps(), &dag_plans)?;
    let mut direct_cids = Vec::new();
    for node in &prog_dag.body.trie_arena {
        if let TrieNode::DirectLeaf(data) = node {
            direct_cids.push(usize::from(data.cid));
        }
    }
    let has_direct = !direct_cids.is_empty()
        || prog_dag
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::Leaf(multi) if multi.overrides_len > 0));
    assert!(
        has_direct,
        "compiled pack must emit DirectLeaf/Direct overrides"
    );
    assert!(
        !prog_dag.body.resume_specs.is_empty(),
        "compiled pack must emit ResumeLeaf/Resume specs"
    );
    // Zero-fallback structural invariant: every DirectLeaf clause carries an empty VmProgram.
    for cid in direct_cids {
        assert!(
            prog_dag.body.clauses[cid].vm.ops.is_empty(),
            "DirectLeaf clause {cid} must carry zero fallback VM bytecode"
        );
    }

    // 1. Compare fused multi-rule pack against compiling every plan independently (unfused).
    let single_progs: Vec<DirectProgram> = dag_plans
        .iter()
        .map(|plan| {
            compiler_svc.compile_with_capabilities(
                &grammar,
                fixtures::verbatim_caps(),
                std::slice::from_ref(plan),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut total_hits = 0_usize;
    for case in &corpus_cases {
        let fused_hits = fixtures::execute_sorted(&prog_dag, case)?;
        let mut expected_single = Vec::new();
        for (rule_idx, single_prog) in single_progs.iter().enumerate() {
            for mut hit in fixtures::execute_sorted(single_prog, case)? {
                hit.rule = RuleOrdinal(rule_idx);
                expected_single.push(hit);
            }
        }
        expected_single.sort_unstable();
        assert_eq!(
            fused_hits, expected_single,
            "fused DecisionDag diverged from per-plan execution on `{}`",
            case.name
        );

        // 2. Independently verify the 3 multi-field DirectLeaf/ResumeLeaf rules against ReferenceTree.
        let extra_actual: Vec<DirectHit> = fused_hits
            .iter()
            .copied()
            .filter(|hit| hit.rule.0 >= base_count)
            .collect();
        let extra_expected = fixtures::eval_extra_dag_plans_reference(&case.provider, base_count);
        assert_eq!(
            extra_actual, extra_expected,
            "multi-field DirectLeaf/ResumeLeaf diverged from ReferenceTree on `{}`",
            case.name
        );
        total_hits += fused_hits.len();
    }
    assert!(
        total_hits > 0,
        "fused decision-DAG differential test must verify non-zero hits"
    );
    Ok(())
}

/// Verify overlapping name branches against the actual provider names, including
/// absent names and a conjunction where one proved test cannot discharge both.
#[test]
fn name_branches_preserve_overlaps_absence_and_conjunctions() -> Result<(), DirectTestError> {
    let condition = |comparison, right| MatchCondition {
        left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
        comparison,
        right,
    };
    let starts = || {
        condition(
            Comparison::StartsWith,
            MatchValue::Bytes(WordText::from("a")),
        )
    };
    let outside = || {
        condition(
            Comparison::NotIn,
            MatchValue::ByteSet(vec![WordText::from("alpha_fn"), WordText::from("beta_fn")]),
        )
    };
    let cases = [
        vec![starts()],
        vec![outside()],
        vec![starts(), outside()],
        vec![condition(
            Comparison::NotEndsWith,
            MatchValue::Bytes(WordText::from("_key")),
        )],
        vec![],
    ];
    let pack = cases.map(|conditions| {
        plans::plan(
            plans::node(
                vec![KindBits(K_IDENT), KindBits(K_BLOCK)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Project,
            ),
            conditions,
            MatchExtent::Single,
        )
    });
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &corpus::synthetic_grammar(),
        fixtures::normalized_caps(),
        &pack,
    )?;
    for case in corpus::build_adversarial_corpus() {
        let tree = ReferenceTree::new(&case.provider);
        let mut expected = Vec::new();
        for (idx, node) in case.provider.nodes.iter().enumerate() {
            if !matches!(node.facts.kind, KindBits(K_IDENT | K_BLOCK)) {
                continue;
            }
            expected.push(tree.hit_for(4, idx));
            if let Some(name) = &node.fact_name {
                let name = name.as_str();
                let outside_set = !matches!(name, "alpha_fn" | "beta_fn");
                if name.starts_with('a') {
                    expected.push(tree.hit_for(0, idx));
                    if outside_set {
                        expected.push(tree.hit_for(2, idx));
                    }
                }
                if outside_set {
                    expected.push(tree.hit_for(1, idx));
                }
                if !name.ends_with("_key") {
                    expected.push(tree.hit_for(3, idx));
                }
            }
        }
        expected.sort_unstable();
        assert_eq!(
            fixtures::execute_sorted(&program, &case)?,
            expected,
            "{}",
            case.name
        );
    }
    Ok(())
}

#[test]
fn repeated_source_alternatives_do_not_multiply_name_hits() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let compile = |words| {
        let root = plans::node(
            vec![KindBits(K_IDENT)],
            vec![StructuralTest::SourceOneOf(words)],
            Vec::new(),
            CaptureMode::Project,
        );
        let predicate = MatchCondition {
            left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
            comparison: Comparison::StartsWith,
            right: MatchValue::Bytes(WordText::from("a")),
        };
        // Aggregate before final deduplication so a second visit is observable.
        let once = MatchCondition {
            left: MatchValue::CountInFile(Box::new(MatchValue::Read(
                Count(0),
                MatchProperty::Start,
            ))),
            comparison: Comparison::Equal,
            right: MatchValue::Number(1_i64.into()),
        };
        let plan = plans::plan(root, vec![predicate, once], MatchExtent::Single);
        compiler.compile_with_capabilities(
            &corpus::synthetic_grammar(),
            fixtures::normalized_caps(),
            &[plan],
        )
    };
    let word = WordText::from("alpha_fn");
    let once = compile(vec![word.clone()])?;
    let twice = compile(vec![word.clone(), word])?;
    let result =
        fixtures::assert_programs_equivalent(&once, &twice, &corpus::build_adversarial_corpus())?;
    assert!(result.total_hits.0 > 0);
    Ok(())
}
