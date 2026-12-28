//! Full-depth Decision-DAG unit tests: 6-level nested `DirectLeaf` across single & multi-valued
//! fields, `ResumeLeaf` prefix handoff into `matcher`, mixed multi-clause `Leaf`, and
//! `prepare_tables` delta cache reuse.

use super::{
    CountingProvider, CountingTree, dispatch_single_root, edge, node, plan, prepare_tables_for,
    shape,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::concepts::screener;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort as _;
use crate::direct_match::concepts::trie_dispatch;
use crate::direct_match::concepts::vm_ir::trie::{LeafOverride, TrieNode};
use crate::direct_match::interface::DirectMatchServicePort as _;
use crate::direct_match::schema::{FileContext, ScreenMode, SourceBytes};
use crate::direct_match::service_test::harness::{DirectTestError, QuietKit, make_exec, test_caps};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{AbsentNodeMask, KindMask, OperatorTag};
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, Navigation,
    Seal, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;

fn build_six_level_plan() -> Vec<ryo_plan::pattern_plan::types::MatchPlan> {
    let leaf_shape = shape(
        vec![KindBits(16)],
        vec![StructuralTest::Source(WordText::from("boom"))],
        Vec::new(),
        CaptureMode::Project,
    );
    let l5 = shape(
        vec![KindBits(15)],
        Vec::new(),
        vec![edge(
            Navigation::Field(FieldCode(6)),
            Seal::Exists,
            leaf_shape,
        )],
        CaptureMode::Local,
    );
    let l4 = shape(
        vec![KindBits(14)],
        Vec::new(),
        vec![edge(Navigation::Field(FieldCode(5)), Seal::Exists, l5)],
        CaptureMode::Local,
    );
    let l3 = shape(
        vec![KindBits(13)],
        Vec::new(),
        vec![edge(Navigation::Field(FieldCode(4)), Seal::Exists, l4)],
        CaptureMode::Local,
    );
    let l2 = shape(
        vec![KindBits(12)],
        Vec::new(),
        vec![edge(Navigation::Field(FieldCode(3)), Seal::Exists, l3)],
        CaptureMode::Local,
    );
    let l1 = shape(
        vec![KindBits(11)],
        Vec::new(),
        vec![edge(Navigation::Field(FieldCode(2)), Seal::Exists, l2)],
        CaptureMode::Local,
    );
    vec![plan(shape(
        vec![KindBits(10)],
        Vec::new(),
        vec![edge(Navigation::Field(FieldCode(1)), Seal::Exists, l1)],
        CaptureMode::Local,
    ))]
}

#[test]
fn six_level_nested_field_chain_streams_multi_children_via_direct_leaf()
-> Result<(), DirectTestError> {
    let plans = build_six_level_plan();

    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], test_caps(), &plans)?;
    assert!(
        program
            .body
            .trie_arena
            .iter()
            .any(|node| matches!(node, TrieNode::DirectLeaf(_))),
        "6-level nested field chain must fuse all the way into DirectLeaf (not capped at depth 3)"
    );

    // Two matching multi-valued children on Field(2) plus one non-matching child in between.
    let src = b"boom nope boom";
    let provider = CountingProvider::new(vec![
        node(1, 0, 0, 14, OperatorTag::Absent, vec![1]),
        node(10, 0, 0, 14, OperatorTag::Absent, vec![2]),
        node(11, 1, 0, 14, OperatorTag::Absent, vec![3, 8, 13]),
        node(12, 2, 0, 4, OperatorTag::Absent, vec![4]),
        node(13, 3, 0, 4, OperatorTag::Absent, vec![5]),
        node(14, 4, 0, 4, OperatorTag::Absent, vec![6]),
        node(15, 5, 0, 4, OperatorTag::Absent, vec![7]),
        node(16, 6, 0, 4, OperatorTag::Absent, vec![]),
        node(12, 2, 5, 9, OperatorTag::Absent, vec![9]),
        node(13, 3, 5, 9, OperatorTag::Absent, vec![10]),
        node(14, 4, 5, 9, OperatorTag::Absent, vec![11]),
        node(15, 5, 5, 9, OperatorTag::Absent, vec![12]),
        node(16, 6, 5, 9, OperatorTag::Absent, vec![]),
        node(12, 2, 10, 14, OperatorTag::Absent, vec![14]),
        node(13, 3, 10, 14, OperatorTag::Absent, vec![15]),
        node(14, 4, 10, 14, OperatorTag::Absent, vec![16]),
        node(15, 5, 10, 14, OperatorTag::Absent, vec![17]),
        node(16, 6, 10, 14, OperatorTag::Absent, vec![]),
    ]);

    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let sc = screener::factory::new(eval, QuietKit);
    let mut sc_scratch = sc.new_scratch();
    assert_eq!(
        sc.screen_file(
            &mut sc_scratch,
            &program,
            "deep.rs".into(),
            SourceBytes(src)
        ),
        Flag::Raised
    );
    let tree = CountingTree(&provider);
    prepare_tables_for(&sc, &mut sc_scratch, &tree, &program, SourceBytes(src));
    let dispatcher = trie_dispatch::factory::new(QuietKit);
    let (cands, resumes, hits, dl_emits, _) =
        dispatch_single_root(&sc, &sc_scratch, &dispatcher, &tree, &program, 1, src)?;
    assert_eq!((cands, resumes, hits, dl_emits), (0, 0, 2, 2));

    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let outcome = exec.execute(
        &mut scratch,
        &program,
        FileContext::from("deep.rs"),
        ByteSlice::from(src.as_slice()),
        ScreenMode::Screened,
    )?;
    let spans: Vec<(u32, u32)> = outcome
        .hits
        .iter()
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(spans, vec![(0, 4), (10, 14)]);
    Ok(())
}

#[test]
fn deep_prefix_with_descendant_tail_promotes_to_resume_leaf_and_matches_identically()
-> Result<(), DirectTestError> {
    // Prefix: Kind 10 -> Field(1): Kind 11 -> Field(2): Kind 12
    // Tail: Descendant Kind 13 with Source("target") -> Project
    let tail_desc = edge(
        Navigation::Descendant,
        Seal::Exists,
        shape(
            vec![KindBits(13)],
            vec![StructuralTest::Source(WordText::from("target"))],
            Vec::new(),
            CaptureMode::Project,
        ),
    );
    let plans = vec![plan(shape(
        vec![KindBits(10)],
        Vec::new(),
        vec![edge(
            Navigation::Field(FieldCode(1)),
            Seal::Exists,
            shape(
                vec![KindBits(11)],
                Vec::new(),
                vec![edge(
                    Navigation::Field(FieldCode(2)),
                    Seal::Exists,
                    shape(
                        vec![KindBits(12)],
                        Vec::new(),
                        vec![tail_desc],
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Local,
            ),
        )],
        CaptureMode::Local,
    ))];

    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], test_caps(), &plans)?;
    assert!(
        program
            .body
            .trie_arena
            .iter()
            .any(|n| matches!(n, TrieNode::ResumeLeaf(_))),
        "deep field prefix + Descendant tail must promote to TrieNode::ResumeLeaf"
    );
    assert!(!program.body.resume_specs.is_empty());

    let src = b"target miss target";
    let provider = CountingProvider::new(vec![
        node(1, 0, 0, 18, OperatorTag::Absent, vec![1]),
        node(10, 0, 0, 18, OperatorTag::Absent, vec![2]),
        node(11, 1, 0, 18, OperatorTag::Absent, vec![3]),
        node(12, 2, 0, 18, OperatorTag::Absent, vec![4, 5, 6]),
        node(13, 0, 0, 6, OperatorTag::Absent, vec![]),
        node(13, 0, 7, 11, OperatorTag::Absent, vec![]),
        node(13, 0, 12, 18, OperatorTag::Absent, vec![]),
    ]);

    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let sc = screener::factory::new(eval, QuietKit);
    let mut sc_scratch = sc.new_scratch();
    assert_eq!(
        sc.screen_file(&mut sc_scratch, &program, "res.rs".into(), SourceBytes(src)),
        Flag::Raised
    );
    let tree = CountingTree(&provider);
    prepare_tables_for(&sc, &mut sc_scratch, &tree, &program, SourceBytes(src));
    let dispatcher = trie_dispatch::factory::new(QuietKit);
    let (cands, resumes, hits, _, rl_emits) =
        dispatch_single_root(&sc, &sc_scratch, &dispatcher, &tree, &program, 1, src)?;
    assert_eq!((cands, resumes, hits, rl_emits), (0, 1, 0, 1));

    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let outcome = exec.execute(
        &mut scratch,
        &program,
        FileContext::from("res.rs"),
        ByteSlice::from(src.as_slice()),
        ScreenMode::Screened,
    )?;
    let spans: Vec<(u32, u32)> = outcome
        .hits
        .iter()
        .map(|hit| (hit.start.0, hit.end.0))
        .collect();
    assert_eq!(spans, vec![(0, 6), (12, 18)]);
    Ok(())
}

fn build_mixed_leaf_plans() -> Vec<ryo_plan::pattern_plan::types::MatchPlan> {
    vec![
        plan(shape(
            vec![KindBits(10)],
            Vec::new(),
            vec![edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                shape(
                    vec![KindBits(11)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        )),
        plan(shape(
            vec![KindBits(10)],
            Vec::new(),
            vec![edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                shape(
                    vec![KindBits(11)],
                    Vec::new(),
                    vec![edge(
                        Navigation::Descendant,
                        Seal::Exists,
                        shape(
                            vec![KindBits(12)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    )],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        )),
        plan(shape(
            vec![KindBits(10)],
            Vec::new(),
            vec![
                edge(
                    Navigation::Field(FieldCode(1)),
                    Seal::Exists,
                    shape(
                        vec![KindBits(11)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                ),
                edge(
                    Navigation::Child,
                    Seal::Count(Count(2)),
                    shape(
                        vec![KindBits(11), KindBits(12)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                ),
            ],
            CaptureMode::Project,
        )),
    ]
}

#[test]
fn multi_clause_leaf_mixes_direct_resume_and_matcher_clauses_cleanly() -> Result<(), DirectTestError>
{
    let plans = build_mixed_leaf_plans();

    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], test_caps(), &plans)?;
    let has_mixed_leaf = program.body.trie_arena.iter().any(|node| {
        if let TrieNode::Leaf(multi) = node {
            let lo = usize::try_from(multi.overrides_start).unwrap_or(0);
            let hi = lo + usize::from(multi.overrides_len);
            let slice = program.body.leaf_overrides.get(lo..hi).unwrap_or(&[]);
            let has_direct = slice
                .iter()
                .any(|&(_, ov)| matches!(ov, LeafOverride::Direct(_)));
            let has_resume = slice
                .iter()
                .any(|&(_, ov)| matches!(ov, LeafOverride::Resume(_)));
            has_direct && has_resume
        } else {
            false
        }
    });
    assert!(
        has_mixed_leaf,
        "shared MultiLeaf must carry both Direct and Resume overrides"
    );

    let provider = CountingProvider::new(vec![
        node(1, 0, 0, 8, OperatorTag::Absent, vec![1]),
        node(10, 0, 0, 8, OperatorTag::Absent, vec![2, 3]),
        node(11, 1, 0, 4, OperatorTag::Absent, vec![4]),
        node(12, 0, 4, 8, OperatorTag::Absent, vec![]),
        node(12, 0, 1, 3, OperatorTag::Absent, vec![]),
    ]);
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let outcome = exec.execute(
        &mut scratch,
        &program,
        FileContext::from("mix.rs"),
        ByteSlice::from(b"abcdefgh".as_slice()),
        ScreenMode::Screened,
    )?;
    let mut rules: Vec<usize> = outcome.hits.iter().map(|hit| hit.rule.0).collect();
    rules.sort_unstable();
    assert_eq!(rules, vec![0, 1, 2]);
    Ok(())
}

#[test]
fn prepare_tables_delta_cache_reuses_tables_across_unrelated_clause_flips_and_pruned_base_clauses()
-> Result<(), DirectTestError> {
    let mut file_clause = plan(shape(
        Vec::new(),
        Vec::new(),
        Vec::new(),
        CaptureMode::Project,
    ));
    file_clause.first.root.element = MatchElement::File;
    file_clause.first.conditions.push(MatchCondition {
        left: MatchValue::Read(Count(0), MatchProperty::File),
        comparison: Comparison::Matches,
        right: MatchValue::Bytes(WordText::from("^match\\.rs$")),
    });

    let base_ast = plan(shape(
        vec![KindBits(16)],
        Vec::new(),
        vec![edge(
            Navigation::Field(FieldCode(1)),
            Seal::Exists,
            shape(
                vec![KindBits(25)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        )],
        CaptureMode::Project,
    ));

    let plans = vec![file_clause, base_ast];
    let comp = compiler::factory::new(QuietKit);
    let program = comp.compile_with_capabilities(&[], test_caps(), &plans)?;
    let src = b"abcd";

    let mut absent = KindMask::EMPTY;
    absent.extend([KindBits(25)]);
    let provider_absent = CountingProvider::with_absent_nodes(
        vec![
            node(1, 0, 0, 4, OperatorTag::Absent, vec![1]),
            node(16, 0, 0, 4, OperatorTag::Absent, vec![]),
        ],
        AbsentNodeMask::Supported(absent),
    );
    let provider_present = CountingProvider::new(vec![
        node(1, 0, 0, 4, OperatorTag::Absent, vec![1]),
        node(16, 0, 0, 4, OperatorTag::Absent, vec![2]),
        node(25, 1, 0, 4, OperatorTag::Absent, vec![]),
    ]);
    let exec_absent = make_exec(&provider_absent);
    let exec_present = make_exec(&provider_present);
    let mut scratch = exec_absent.new_scratch();
    let out1 = exec_absent.execute(
        &mut scratch,
        &program,
        FileContext::from("match.rs"),
        ByteSlice::from(src.as_slice()),
        ScreenMode::Screened,
    )?;
    assert_eq!(out1.hits.len(), 1);
    assert_eq!(out1.hits[0].rule.0, 0);

    let out2 = exec_present.execute(
        &mut scratch,
        &program,
        FileContext::from("other.rs"),
        ByteSlice::from(src.as_slice()),
        ScreenMode::Screened,
    )?;
    assert_eq!(out2.hits.len(), 1);
    assert_eq!(out2.hits[0].rule.0, 1);
    Ok(())
}
