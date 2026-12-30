//! Decision-DAG unit tests: collapsed `effective_kind_trie`, `ParentAscend` correctness,
//! zero-matcher `DirectLeaf` execution (root-only, single-child, and deep multi-level chains),
//! and `ResumeLeaf` prefix handoff.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::decision_dag;
use super::super::super::concepts::evaluator;
use super::super::super::concepts::flow_reachability;
use super::super::super::concepts::screener;
use super::super::super::concepts::screener::constants::KF_ACTIVE;
use super::super::super::concepts::screener::interface::ScreenerServicePort;
use super::super::super::concepts::vm_ir::schema::{SourceBytes, TRIE_EMPTY};
use super::super::super::concepts::vm_trie::schema::TrieNode;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{ExecutionProfile, FileContext};
use super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::fixtures::{self, CountingNode, CountingProvider, CountingTree};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::OperatorTag;
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchProperty, MatchValue, Navigation, Seal,
    StructuralFactValue, StructuralTest,
};
use ryo_relations::description::types::WordText;

#[test]
fn effective_kind_trie_collapses_dead_splits_and_clears_kf_active() -> Result<(), DirectTestError> {
    let mut dead_text_plan = fixtures::plan(fixtures::shape(
        vec![KindBits(10)],
        vec![StructuralTest::Source(WordText::from("dead_needle_xyz"))],
        Vec::new(),
        CaptureMode::Project,
    ));
    dead_text_plan.first.conditions.push(MatchCondition {
        left: MatchValue::Read(Count(0), MatchProperty::File),
        comparison: Comparison::Matches,
        right: MatchValue::Bytes(WordText::from("^only_other\\.src$")),
    });
    let plans = vec![
        dead_text_plan,
        fixtures::plan(fixtures::shape(
            vec![KindBits(10)],
            Vec::new(),
            vec![fixtures::edge(
                Navigation::Parent,
                Seal::Exists,
                fixtures::shape(
                    vec![KindBits(1)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        )),
        fixtures::plan(fixtures::shape(
            vec![KindBits(14)],
            vec![StructuralTest::Source(WordText::from("never_in_file_qrs"))],
            Vec::new(),
            CaptureMode::Project,
        )),
    ];
    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], harness::test_caps(), &plans)?;
    let src = b"z_ok a_no";
    let provider = CountingProvider::new(vec![
        fixtures::node(1, 0, 0, 9, OperatorTag::Absent, vec![1, 2]),
        fixtures::node(10, 0, 0, 4, OperatorTag::Absent, vec![]),
        fixtures::node(14, 0, 5, 9, OperatorTag::Absent, vec![]),
    ]);

    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let sc = screener::factory::new(eval, QuietKit);
    let mut sc_scratch = sc.new_scratch();
    assert_eq!(
        sc.screen_file(&mut sc_scratch, &program, "t.rs".into(), SourceBytes(src)),
        Flag::Raised
    );
    let tree = CountingTree(&provider);
    fixtures::prepare_tables_for(&sc, &mut sc_scratch, &tree, &program, SourceBytes(src));
    let view = sc.active_view(&sc_scratch);
    assert!(view.effective_kind_trie.len() > 14);
    assert!(view.kind_flags.len() > 14);
    assert_ne!(view.effective_kind_trie[10], TRIE_EMPTY);
    assert_ne!(view.kind_flags[10].0 & KF_ACTIVE, 0);
    assert_eq!(view.effective_kind_trie[14], TRIE_EMPTY);
    assert_eq!(view.kind_flags[14].0 & KF_ACTIVE, 0);

    let mut exec = harness::make_exec(&provider);
    let mut profile = ExecutionProfile::from(&program);
    let outcome = exec.execute_profiled(
        &program,
        FileContext::from("t.rs"),
        ByteSlice::from(src.as_slice()),
        &mut profile,
    )?;
    let hit_rules: Vec<usize> = outcome.hits.iter().map(|hit| hit.rule.0).collect();
    assert_eq!(hit_rules, vec![1]);
    assert!(profile.structural_hits.0 >= 1);
    Ok(())
}

#[test]
fn parent_ascend_rejects_mismatched_grandparent_and_matches_exact_grandparent()
-> Result<(), DirectTestError> {
    let plans = vec![fixtures::plan(fixtures::shape(
        vec![KindBits(10)],
        vec![StructuralTest::Fact {
            property: SyntaxProperty::BindingReads,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Number(0.into()),
        }],
        vec![
            fixtures::edge(
                Navigation::Parent,
                Seal::Exists,
                fixtures::shape(
                    vec![KindBits(2)],
                    Vec::new(),
                    vec![fixtures::edge(
                        Navigation::Parent,
                        Seal::Exists,
                        fixtures::shape(
                            vec![KindBits(3)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    )],
                    CaptureMode::Local,
                ),
            ),
            fixtures::edge(
                Navigation::Shadowed,
                Seal::Exists,
                fixtures::shape(
                    vec![KindBits(10)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Local,
                ),
            ),
        ],
        CaptureMode::Project,
    ))];

    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], harness::test_caps(), &plans)?;

    let wrong_grandparent = CountingProvider::new(vec![
        fixtures::node(4, 0, 0, 4, OperatorTag::Absent, vec![1]),
        fixtures::node(2, 0, 0, 4, OperatorTag::Absent, vec![2]),
        CountingNode {
            fact_number: Some(0),
            has_shadowed: Flag::Raised,
            ..fixtures::node(10, 0, 0, 4, OperatorTag::Absent, vec![])
        },
    ]);
    let mut exec1 = harness::make_exec(&wrong_grandparent);
    let out1 = exec1.execute(
        &program,
        FileContext::from("a.rs"),
        ByteSlice::from(b"abcd".as_slice()),
    )?;
    assert_eq!(out1.hits.len(), 0);

    let right_grandparent = CountingProvider::new(vec![
        fixtures::node(3, 0, 0, 4, OperatorTag::Absent, vec![1]),
        fixtures::node(2, 0, 0, 4, OperatorTag::Absent, vec![2]),
        CountingNode {
            fact_number: Some(0),
            has_shadowed: Flag::Raised,
            ..fixtures::node(10, 0, 0, 4, OperatorTag::Absent, vec![])
        },
    ]);
    let mut exec2 = harness::make_exec(&right_grandparent);
    let out2 = exec2.execute(
        &program,
        FileContext::from("b.rs"),
        ByteSlice::from(b"abcd".as_slice()),
    )?;
    assert_eq!(out2.hits.len(), 1);
    Ok(())
}

#[test]
fn root_only_and_single_child_captured_clauses_compile_to_direct_leaf_with_zero_matcher_calls()
-> Result<(), DirectTestError> {
    let plans = vec![
        fixtures::plan(fixtures::shape(
            vec![KindBits(15)],
            vec![StructuralTest::Source(WordText::from("exact_hit"))],
            Vec::new(),
            CaptureMode::Project,
        )),
        fixtures::plan(fixtures::shape(
            vec![KindBits(16)],
            Vec::new(),
            vec![fixtures::edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                fixtures::shape(
                    vec![KindBits(20)],
                    vec![StructuralTest::Source(WordText::from("eval"))],
                    Vec::new(),
                    CaptureMode::Project,
                ),
            )],
            CaptureMode::Local,
        )),
    ];
    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], harness::test_caps(), &plans)?;
    assert!(
        program
            .body
            .trie_arena
            .iter()
            .filter(|n| matches!(n, TrieNode::DirectLeaf(_)))
            .count()
            >= 2,
        "both root-only and single-child captured clauses must promote to TrieNode::DirectLeaf"
    );

    let src = b"exact_hit eval(x)";
    let provider = CountingProvider::new(vec![
        fixtures::node(1, 0, 0, 17, OperatorTag::Absent, vec![1, 2]),
        fixtures::node(15, 0, 0, 9, OperatorTag::Absent, vec![]),
        fixtures::node(16, 0, 10, 17, OperatorTag::Absent, vec![3]),
        fixtures::node(20, 1, 10, 14, OperatorTag::Absent, vec![]),
    ]);
    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let sc = screener::factory::new(eval, QuietKit);
    let mut sc_scratch = sc.new_scratch();
    assert_eq!(
        sc.screen_file(&mut sc_scratch, &program, "dl.rs".into(), SourceBytes(src)),
        Flag::Raised
    );
    let tree = CountingTree(&provider);
    fixtures::prepare_tables_for(&sc, &mut sc_scratch, &tree, &program, SourceBytes(src));
    let dispatcher = decision_dag::factory::new(QuietKit);

    let (c1, r1, h1, dl1, _) =
        fixtures::dispatch_single_root(&sc, &sc_scratch, &dispatcher, &tree, &program, 1, src)?;
    assert_eq!((c1, r1, h1, dl1), (0, 0, 1, 1));

    let (c2, r2, h2, dl2, _) =
        fixtures::dispatch_single_root(&sc, &sc_scratch, &dispatcher, &tree, &program, 2, src)?;
    assert_eq!((c2, r2, h2, dl2), (0, 0, 1, 1));

    let mut exec = harness::make_exec(&provider);
    let outcome = exec.execute(
        &program,
        FileContext::from("dl.rs"),
        ByteSlice::from(src.as_slice()),
    )?;
    let got: Vec<(usize, u32, u32)> = outcome
        .hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 0, 9), (1, 10, 14)]);
    Ok(())
}
