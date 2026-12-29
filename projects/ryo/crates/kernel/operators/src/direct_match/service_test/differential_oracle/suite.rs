//! Fast (`< 2s`) reusable in-process differential oracle test suite and `assert_programs_equivalent`.
//!
//! Upcoming compiler passes (Tier 3 Fused Decision-DAG, Tier 2A Root Inversion) can plug directly
//! into [`assert_programs_equivalent`] over [`corpus::build_adversarial_corpus`] to assert
//! bit-for-bit identical sorted [`DirectHit`] vectors across deep nesting, wide siblings,
//! overlapping/identical spans, mixed tokens/nodes, and all structural axes/seals.

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_ir::trie::TrieNode;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{
    DirectHit, DirectProgram, FileContext, NodeIdentity, RuleOrdinal, ScreenMode,
};
use super::super::harness::{self, DirectTestError, FixtureProvider, QuietKit};
use super::corpus::{self, K_BLOCK, K_CALL, K_IDENT, K_LIT, K_WRAP, SyntheticCase};
use super::plans;
use ryo_language::author::types::ByteSlice;
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchExtent, MatchPlan, MatchProperty, MatchValue,
    Navigation, Seal, StructuralTest,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::time::Instant;

/// Summary returned by [`assert_programs_equivalent`] to prevent vacuous zero-hit checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct DifferentialSummary {
    /// Number of synthetic corpus trees verified.
    pub(in super::super) cases_checked: Count,
    /// Total sorted hits verified bit-for-bit equal across the corpus.
    pub(in super::super) total_hits: Count,
}

const fn verbatim_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

const fn normalized_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

fn execute_sorted(
    program: &DirectProgram,
    case: &SyntheticCase,
) -> Result<Vec<DirectHit>, DirectTestError> {
    let exec = harness::make_exec(&case.provider);
    let mut scratch = exec.new_scratch();
    let mut hits = exec
        .execute(
            &mut scratch,
            program,
            FileContext::from(case.name.as_str()),
            ByteSlice::from(case.source.as_slice()),
            ScreenMode::Screened,
        )?
        .hits;
    hits.sort_unstable();
    Ok(hits)
}

/// Core reusable differential oracle asserting bit-for-bit identical sorted `DirectHit` vectors
/// between any two compiled `DirectProgram`s across every tree in `corpus`.
pub(in super::super) fn assert_programs_equivalent(
    prog_a: &DirectProgram,
    prog_b: &DirectProgram,
    corpus_cases: &[SyntheticCase],
) -> Result<DifferentialSummary, DirectTestError> {
    let mut total_hits = 0_usize;
    for case in corpus_cases {
        let hits_a = execute_sorted(prog_a, case)?;
        let hits_b = execute_sorted(prog_b, case)?;
        assert_eq!(
            hits_a,
            hits_b,
            "differential mismatch on case `{}` (prog_a={} hits, prog_b={} hits)",
            case.name,
            hits_a.len(),
            hits_b.len()
        );
        total_hits += hits_a.len();
    }
    Ok(DifferentialSummary {
        cases_checked: Count(corpus_cases.len()),
        total_hits: Count(total_hits),
    })
}

/// Independent brute-force tree oracle over `FixtureProvider` (zero compiler tries, zero VM).
struct ReferenceTree<'a> {
    provider: &'a FixtureProvider,
    parents: Vec<usize>,
}

impl<'a> ReferenceTree<'a> {
    fn new(provider: &'a FixtureProvider) -> Self {
        let mut parents = vec![usize::MAX; provider.nodes.len()];
        for (pidx, node_ref) in provider.nodes.iter().enumerate() {
            for &cidx in &node_ref.children {
                if let Some(slot) = parents.get_mut(cidx) {
                    *slot = pidx;
                }
            }
        }
        Self { provider, parents }
    }

    fn count_ancestors(&self, start_node: usize, kind: KindBits) -> usize {
        let mut count = 0_usize;
        let mut cur = self.parents.get(start_node).copied().unwrap_or(usize::MAX);
        while cur != usize::MAX {
            if self.provider.nodes[cur].facts.kind == kind {
                count += 1;
            }
            cur = self.parents.get(cur).copied().unwrap_or(usize::MAX);
        }
        count
    }

    fn has_descendant_kind(&self, root_node: usize, target_kind: KindBits) -> Flag {
        let mut stack: Vec<usize> = self.provider.nodes[root_node].children.clone();
        while let Some(idx) = stack.pop() {
            if self.provider.nodes[idx].facts.kind == target_kind {
                return Flag::Raised;
            }
            stack.extend_from_slice(&self.provider.nodes[idx].children);
        }
        Flag::Lowered
    }

    fn hit_for(&self, rule: usize, node_idx: usize) -> DirectHit {
        let facts = self.provider.nodes[node_idx].facts;
        DirectHit {
            rule: RuleOrdinal(rule),
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            start: facts.span.start,
            end: facts.span.end,
        }
    }
}

#[test]
fn differential_screened_vs_unscreened() -> Result<(), DirectTestError> {
    let started = Instant::now();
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
    let prog_screened =
        compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &screened_plans)?;
    let prog_pruned =
        compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &unscreened_pack)?;
    let prog_normalized =
        compiler_svc.compile_with_capabilities(&grammar, normalized_caps(), &screened_plans)?;

    assert!(
        prog_screened.profile.screen_summary.screened_clauses.0 == screened_plans.len(),
        "baseline pack must be fully screened"
    );
    assert!(
        prog_pruned.profile.screen_summary.unscreened_clauses.0 >= 1,
        "unscreened pack variant must exercise UnscreenedPack policy"
    );

    let sum_pruned = assert_programs_equivalent(&prog_screened, &prog_pruned, &corpus_cases)?;
    let sum_norm = assert_programs_equivalent(&prog_screened, &prog_normalized, &corpus_cases)?;
    assert!(
        sum_pruned.total_hits.0 > 0,
        "differential screened oracle must be non-vacuous"
    );
    assert_eq!(sum_pruned, sum_norm);
    assert!(
        started.elapsed().as_millis() < 2000,
        "differential_screened_vs_unscreened exceeded 2s budget"
    );
    Ok(())
}

#[test]
fn differential_grammar_pruned_and_decision_daged_vs_isolated() -> Result<(), DirectTestError> {
    let started = Instant::now();
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let pack = plans::comprehensive_pack();
    let compiler_svc = compiler::factory::new(QuietKit);

    let prog_grammar = compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &pack)?;
    let prog_no_grammar = compiler_svc.compile_with_capabilities(&[], verbatim_caps(), &pack)?;
    let sum_grammar = assert_programs_equivalent(&prog_grammar, &prog_no_grammar, &corpus_cases)?;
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
                normalized_caps(),
                std::slice::from_ref(single),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    for case in &corpus_cases {
        let fused_hits = execute_sorted(&prog_grammar, case)?;
        let mut isolated_union = Vec::with_capacity(fused_hits.len());
        for (rule_idx, single_prog) in isolated_progs.iter().enumerate() {
            for mut hit in execute_sorted(single_prog, case)? {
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
    assert!(
        started.elapsed().as_millis() < 2000,
        "differential_grammar_pruned_and_decision_daged_vs_isolated exceeded 2s budget"
    );
    Ok(())
}

#[test]
fn differential_keyed_vs_unkeyed_joins() -> Result<(), DirectTestError> {
    let started = Instant::now();
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let (keyed_plans, unkeyed_plans) = plans::keyed_vs_unkeyed_pair();
    let compiler_svc = compiler::factory::new(QuietKit);

    let prog_keyed =
        compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &keyed_plans)?;
    let prog_unkeyed =
        compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &unkeyed_plans)?;
    let summary = assert_programs_equivalent(&prog_keyed, &prog_unkeyed, &corpus_cases)?;
    assert!(
        summary.total_hits.0 > 0,
        "keyed vs unkeyed joins must produce hits"
    );
    assert!(
        started.elapsed().as_millis() < 2000,
        "differential_keyed_vs_unkeyed_joins exceeded 2s budget"
    );
    Ok(())
}

#[test]
fn differential_root_inversion_and_edge_rewrites() -> Result<(), DirectTestError> {
    let started = Instant::now();
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let (plans_a, plans_b) = plans::root_inversion_and_rewrite_pair();
    let compiler_svc = compiler::factory::new(QuietKit);

    let prog_a = compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &plans_a)?;
    let prog_b = compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &plans_b)?;
    let summary = assert_programs_equivalent(&prog_a, &prog_b, &corpus_cases)?;
    assert!(
        summary.total_hits.0 > 0,
        "root inversion & edge rewrites must produce hits"
    );
    assert!(
        started.elapsed().as_millis() < 2000,
        "differential_root_inversion_and_edge_rewrites exceeded 2s budget"
    );
    Ok(())
}

fn build_reference_oracle_plans() -> Vec<MatchPlan> {
    vec![
        plans::plan(
            plans::node(
                vec![KindBits(K_CALL)],
                Vec::new(),
                vec![plans::edge(
                    Navigation::Descendant,
                    Seal::Absent,
                    plans::node(
                        vec![KindBits(K_WRAP)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            vec![MatchCondition {
                left: MatchValue::AncestorCount(Count(0), vec![KindBits(K_BLOCK)]),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(2_i64.into()),
            }],
            MatchExtent::Single,
        ),
        plans::plan(
            plans::node(
                vec![KindBits(K_BLOCK)],
                Vec::new(),
                vec![plans::edge(
                    Navigation::Child,
                    Seal::First,
                    plans::node(
                        vec![KindBits(K_IDENT)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Span(Count(1)),
        ),
        plans::plan(
            plans::node(
                vec![KindBits(K_BLOCK)],
                Vec::new(),
                vec![plans::edge(
                    Navigation::Child,
                    Seal::Last,
                    plans::node(
                        vec![KindBits(K_LIT)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Span(Count(1)),
        ),
        plans::plan(
            plans::node(
                vec![KindBits(K_IDENT)],
                Vec::new(),
                vec![plans::edge(
                    Navigation::After,
                    Seal::Exists,
                    plans::node(
                        vec![KindBits(K_IDENT)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
            }],
            MatchExtent::Single,
        ),
    ]
}

fn eval_reference_case(provider: &FixtureProvider) -> Vec<DirectHit> {
    let tree = ReferenceTree::new(provider);
    let mut expected = Vec::new();
    for (idx, cur) in provider.nodes.iter().enumerate() {
        if cur.facts.kind == KindBits(K_CALL)
            && tree.count_ancestors(idx, KindBits(K_BLOCK)) >= 2
            && tree.has_descendant_kind(idx, KindBits(K_WRAP)) == Flag::Lowered
        {
            expected.push(tree.hit_for(0, idx));
        }
        if cur.facts.kind == KindBits(K_BLOCK) {
            if let Some(&first_id) = cur
                .children
                .iter()
                .find(|&&child| provider.nodes[child].facts.kind == KindBits(K_IDENT))
            {
                let mut hit = tree.hit_for(1, idx);
                let child_span = provider.nodes[first_id].facts.span;
                hit.start = hit.start.min(child_span.start);
                hit.end = hit.end.max(child_span.end);
                expected.push(hit);
            }
            if let Some(&last_lit) = cur
                .children
                .iter()
                .rev()
                .find(|&&child| provider.nodes[child].facts.kind == KindBits(K_LIT))
            {
                let mut hit = tree.hit_for(2, idx);
                let child_span = provider.nodes[last_lit].facts.span;
                hit.start = hit.start.min(child_span.start);
                hit.end = hit.end.max(child_span.end);
                expected.push(hit);
            }
        }
        if cur.facts.kind == KindBits(K_IDENT)
            && let Some(pidx) = tree
                .parents
                .get(idx)
                .copied()
                .filter(|&parent| parent != usize::MAX)
            && let Some(my_name) = cur.fact_name.as_deref()
        {
            let siblings = &provider.nodes[pidx].children;
            if let Some(my_pos) = siblings.iter().position(|&child| child == idx) {
                let has_prior_same = siblings[..my_pos].iter().any(|&sib| {
                    let snode = &provider.nodes[sib];
                    snode.facts.kind == KindBits(K_IDENT)
                        && snode.fact_name.as_deref() == Some(my_name)
                });
                if has_prior_same {
                    expected.push(tree.hit_for(3, idx));
                }
            }
        }
    }
    expected.sort_unstable();
    expected
}

#[test]
fn differential_against_independent_reference_oracle() -> Result<(), DirectTestError> {
    let started = Instant::now();
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let oracle_plans = build_reference_oracle_plans();
    let compiler_svc = compiler::factory::new(QuietKit);
    let program =
        compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &oracle_plans)?;
    let mut total_verified = 0_usize;

    for case in &corpus_cases {
        let actual = execute_sorted(&program, case)?;
        let expected = eval_reference_case(&case.provider);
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
    assert!(
        started.elapsed().as_millis() < 2000,
        "differential_against_independent_reference_oracle exceeded 2s budget"
    );
    Ok(())
}

fn build_dag_differential_plans() -> Vec<MatchPlan> {
    let mut dag_plans = plans::comprehensive_pack();
    dag_plans.push(plans::plan(
        plans::node(
            vec![KindBits(K_BLOCK)],
            Vec::new(),
            vec![plans::edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                plans::node(
                    vec![KindBits(K_CALL)],
                    Vec::new(),
                    vec![plans::edge(
                        Navigation::Field(FieldCode(1)),
                        Seal::Exists,
                        plans::node(
                            vec![KindBits(K_IDENT)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Project,
                        ),
                    )],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Local,
        ),
        Vec::new(),
        MatchExtent::Single,
    ));
    dag_plans.push(plans::plan(
        plans::node(
            vec![KindBits(K_CALL)],
            Vec::new(),
            vec![plans::edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                plans::node(
                    vec![KindBits(K_IDENT)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Project,
                ),
            )],
            CaptureMode::Local,
        ),
        Vec::new(),
        MatchExtent::Single,
    ));
    dag_plans.push(plans::plan(
        plans::node(
            vec![KindBits(K_BLOCK)],
            Vec::new(),
            vec![plans::edge(
                Navigation::Field(FieldCode(1)),
                Seal::Exists,
                plans::node(
                    vec![KindBits(K_CALL)],
                    Vec::new(),
                    vec![plans::edge(
                        Navigation::Descendant,
                        Seal::Exists,
                        plans::node(
                            vec![KindBits(K_IDENT)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Project,
                        ),
                    )],
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Local,
        ),
        Vec::new(),
        MatchExtent::Single,
    ));
    dag_plans
}

/// Brute-force reference evaluator for the 3 multi-field `DirectLeaf`/`ResumeLeaf` plans appended
/// to `build_dag_differential_plans`.
fn eval_extra_dag_plans_reference(
    provider: &FixtureProvider,
    base_rule_count: usize,
) -> Vec<DirectHit> {
    let tree = ReferenceTree::new(provider);
    let mut expected = Vec::new();
    let mut seen: Vec<(usize, usize)> = Vec::new();
    let mut push_unique = |rule_idx: usize, node_idx: usize| {
        if !seen.contains(&(rule_idx, node_idx)) {
            seen.push((rule_idx, node_idx));
            expected.push(tree.hit_for(rule_idx, node_idx));
        }
    };
    for cur in &provider.nodes {
        if cur.facts.kind == KindBits(K_BLOCK) {
            for &child in &cur.children {
                let cnode = &provider.nodes[child];
                if cnode.facts.field == FieldCode(1) && cnode.facts.kind == KindBits(K_CALL) {
                    for &grand in &cnode.children {
                        let gnode = &provider.nodes[grand];
                        if gnode.facts.field == FieldCode(1)
                            && gnode.facts.kind == KindBits(K_IDENT)
                        {
                            push_unique(base_rule_count, grand);
                        }
                    }
                    let mut stack = cnode.children.clone();
                    while let Some(desc) = stack.pop() {
                        let dnode = &provider.nodes[desc];
                        if dnode.facts.kind == KindBits(K_IDENT) {
                            push_unique(base_rule_count + 2, desc);
                        }
                        stack.extend(&dnode.children);
                    }
                }
            }
        }
        if cur.facts.kind == KindBits(K_CALL) {
            for &child in &cur.children {
                let cnode = &provider.nodes[child];
                if cnode.facts.field == FieldCode(1) && cnode.facts.kind == KindBits(K_IDENT) {
                    push_unique(base_rule_count + 1, child);
                }
            }
        }
    }
    expected.sort_unstable();
    expected
}

#[test]
fn differential_fused_decision_dag_direct_and_resume_vs_plain_matcher()
-> Result<(), DirectTestError> {
    let started = Instant::now();
    let corpus_cases = corpus::build_adversarial_corpus();
    let grammar = corpus::synthetic_grammar();
    let base_count = plans::comprehensive_pack().len();
    let dag_plans = build_dag_differential_plans();

    let compiler_svc = compiler::factory::new(QuietKit);
    let prog_dag = compiler_svc.compile_with_capabilities(&grammar, verbatim_caps(), &dag_plans)?;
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
                verbatim_caps(),
                std::slice::from_ref(plan),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut total_hits = 0_usize;
    for case in &corpus_cases {
        let fused_hits = execute_sorted(&prog_dag, case)?;
        let mut expected_single = Vec::new();
        for (rule_idx, single_prog) in single_progs.iter().enumerate() {
            for mut hit in execute_sorted(single_prog, case)? {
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
        let extra_expected = eval_extra_dag_plans_reference(&case.provider, base_count);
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
    assert!(
        started.elapsed().as_millis() < 2000,
        "differential_fused_decision_dag_direct_and_resume_vs_plain_matcher exceeded 2s budget"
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
        normalized_caps(),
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
        assert_eq!(execute_sorted(&program, &case)?, expected, "{}", case.name);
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
        compiler.compile_with_capabilities(&corpus::synthetic_grammar(), normalized_caps(), &[plan])
    };
    let word = WordText::from("alpha_fn");
    let once = compile(vec![word.clone()])?;
    let twice = compile(vec![word.clone(), word])?;
    let result = assert_programs_equivalent(&once, &twice, &corpus::build_adversarial_corpus())?;
    assert!(result.total_hits.0 > 0);
    Ok(())
}
