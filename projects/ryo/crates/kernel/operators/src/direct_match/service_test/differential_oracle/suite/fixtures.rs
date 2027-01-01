//! Reference oracle fixtures and equivalence runner for the differential suite.

#![cfg(test)]

use super::super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::super::schema::{
    DirectHit, DirectProgram, FileContext, NodeIdentity, RuleOrdinal,
};
use super::super::super::harness::fixtures::{self as harness, DirectTestError, FixtureProvider};
use super::super::corpus::fixtures::{K_BLOCK, K_CALL, K_IDENT, K_LIT, K_WRAP, SyntheticCase};
use super::super::plans::fixtures as plans;
use ryo_language::author::types::ByteSlice;
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchExtent, MatchPlan, MatchProperty, MatchValue,
    Navigation, Seal,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

/// Summary returned by [`assert_programs_equivalent`] to prevent vacuous zero-hit checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super::super) struct DifferentialSummary {
    /// Number of synthetic corpus trees verified.
    pub(in super::super::super) cases_checked: Count,
    /// Total sorted hits verified bit-for-bit equal across the corpus.
    pub(in super::super::super) total_hits: Count,
}

pub(super) const fn verbatim_caps() -> ProviderCapabilities {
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

pub(super) const fn normalized_caps() -> ProviderCapabilities {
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

pub(super) fn execute_sorted(
    program: &DirectProgram,
    case: &SyntheticCase,
) -> Result<Vec<DirectHit>, DirectTestError> {
    let mut exec = harness::make_exec(&case.provider);
    let mut hits = exec
        .execute(
            program,
            FileContext::from(case.name.as_str()),
            ByteSlice::from(case.source.as_slice()),
        )?
        .hits;
    hits.sort_unstable();
    Ok(hits)
}

/// Core reusable differential oracle asserting bit-for-bit identical sorted `DirectHit` vectors
/// between any two compiled `DirectProgram`s across every tree in `corpus`.
pub(in super::super::super) fn assert_programs_equivalent(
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
pub(super) struct ReferenceTree<'a> {
    provider: &'a FixtureProvider,
    parents: Vec<usize>,
}

impl<'a> ReferenceTree<'a> {
    pub(super) fn new(provider: &'a FixtureProvider) -> Self {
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

    pub(super) fn hit_for(&self, rule: usize, node_idx: usize) -> DirectHit {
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

pub(super) fn build_reference_oracle_plans() -> Vec<MatchPlan> {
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

pub(super) fn eval_reference_case(provider: &FixtureProvider) -> Vec<DirectHit> {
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

pub(super) fn build_dag_differential_plans() -> Vec<MatchPlan> {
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
pub(super) fn eval_extra_dag_plans_reference(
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
        if cur.facts.kind == KindBits(K_CALL) {
            for &child in &cur.children {
                let cnode = &provider.nodes[child];
                if cnode.facts.field == FieldCode(1) && cnode.facts.kind == KindBits(K_IDENT) {
                    push_unique(base_rule_count + 1, child);
                }
            }
        }
        if cur.facts.kind != KindBits(K_BLOCK) {
            continue;
        }
        for &child in &cur.children {
            let cnode = &provider.nodes[child];
            if cnode.facts.field != FieldCode(1) || cnode.facts.kind != KindBits(K_CALL) {
                continue;
            }
            for &grand in &cnode.children {
                let gnode = &provider.nodes[grand];
                if gnode.facts.field == FieldCode(1) && gnode.facts.kind == KindBits(K_IDENT) {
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
    expected.sort_unstable();
    expected
}
