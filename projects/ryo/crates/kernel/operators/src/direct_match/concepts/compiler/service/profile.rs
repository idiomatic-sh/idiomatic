//! Static RyoQL cost profile (`EXPLAIN`) builder for compiled packs.

use super::super::constants::HIGH_FANOUT_LIMIT;
use super::super::types::DraftClause;
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::CapturePattern;
use crate::direct_match::schema::{
    ClauseId, ClauseOwner, CompiledShape, ConditionRegex, KindFanout, ProgramProfile, RuleOrdinal,
};
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{EdgeKey, MatchElement, MatchPlan, Navigation, PlanProfile};
use ryo_table::table::types::Count;

fn tally_shape(s: &CompiledShape, p: &mut PlanProfile, pushed: &mut Count) {
    pushed.0 += s.fact_tests.len()
        + s.fact_or_tests.len()
        + s.join_tests.len()
        + s.field_index_tests.len();
    p.regex_predicates.0 += s.matches.len()
        + s.excludes.len()
        + usize::from(matches!(s.capture_pattern, CapturePattern::Group(_)));
    for e in &s.edges {
        if e.target.element != MatchElement::Node {
            p.token_edges.0 += 1;
        }
        match e.navigation {
            Navigation::After | Navigation::Before => {
                if matches!(e.key, EdgeKey::Equal { .. }) {
                    p.keyed_sibling_edges.0 += 1;
                } else {
                    p.unkeyed_sibling_edges.0 += 1;
                }
            }
            Navigation::Descendant => p.descendant_edges.0 += 1,
            Navigation::Parent | Navigation::Nearest | Navigation::Ancestor => {
                p.ancestor_edges.0 += 1;
            }
            _ => {}
        }
        tally_shape(&e.target, p, pushed);
    }
}

pub(super) fn build_profile(
    plans: &[MatchPlan],
    drafts: &[DraftClause],
    bk: &[Vec<ClauseId>],
    tbk: &[Vec<ClauseId>],
    at: &[ClauseId],
) -> ProgramProfile {
    let mut fanout_vec: Vec<KindFanout> = bk
        .iter()
        .enumerate()
        .filter_map(|(k, b)| {
            let total = b.len();
            if total == 0 {
                return None;
            }
            let Ok(code) = u16::try_from(k) else {
                return None;
            };
            Some(KindFanout {
                kind: KindBits(code),
                clauses: Count(total),
            })
        })
        .collect();
    fanout_vec.sort_by(|a, b| {
        b.clauses
            .0
            .cmp(&a.clauses.0)
            .then_with(|| a.kind.cmp(&b.kind))
    });
    fanout_vec.truncate(HIGH_FANOUT_LIMIT);
    let max_f = bk
        .iter()
        .map(Vec::len)
        .chain(tbk.iter().map(|b| b.len() + at.len()))
        .chain([at.len()])
        .max()
        .unwrap_or(0);
    let mut prof = ProgramProfile {
        rules: Count(plans.len()),
        clauses: Count(drafts.len()),
        max_anchor_fanout: Count(max_f),
        high_fanout_kinds: fanout_vec.into_boxed_slice(),
        ..ProgramProfile::default()
    };
    let mut rp: Vec<PlanProfile> = plans
        .iter()
        .map(|plan| PlanProfile {
            clauses: (1 + plan.alternatives.len()).into(),
            ..PlanProfile::default()
        })
        .collect();
    let mut hu = vec![Flag::Lowered; plans.len()];
    let mut hc = vec![Flag::Lowered; plans.len()];
    let mut owners = Vec::with_capacity(drafts.len());
    for d in drafts {
        let c = &d.clause;
        let ri = c.rule.0;
        let p = &mut rp[ri];
        owners.push(ClauseOwner {
            rule: c.rule,
            clause_in_rule: c.clause_in_rule,
        });
        if c.literal_groups.is_empty()
            && c.regex_ids.is_empty()
            && c.file_guards.is_empty()
            && c.file_or_groups.is_empty()
        {
            prof.unscreened_clauses.0 += 1;
            hu[ri] = Flag::Raised;
        } else {
            prof.screened_clauses.0 += 1;
        }
        if d.root.element != MatchElement::Node {
            p.token_root_clauses.0 += 1;
        }
        if c.needs_tokens == Flag::Raised {
            prof.token_needing_clauses.0 += 1;
        }
        if c.needs_cfg == Flag::Raised {
            prof.cfg_needing_clauses.0 += 1;
            hc[ri] = Flag::Raised;
        }
        if c.has_window == Flag::Raised {
            prof.window_clauses.0 += 1;
        }
        p.or_groups.0 += c.file_or_groups.len() + c.or_groups.len();
        tally_shape(&d.root, p, &mut prof.pushed_fact_predicates);
        for cond in c.conditions.iter().chain(
            c.or_groups
                .iter()
                .flat_map(|g| g.0.iter().flat_map(|b| b.iter())),
        ) {
            if !cond.reads.is_empty() {
                prof.unpushed_fact_predicates.0 += 1;
            }
            if matches!(cond.regex, ConditionRegex::Pattern(_)) {
                p.regex_predicates.0 += 1;
            }
            if classify::has_win(&cond.condition.left) == Flag::Raised
                || classify::has_win(&cond.condition.right) == Flag::Raised
            {
                p.window_conditions.0 += 1;
            }
            for r in &cond.reads {
                if classify::is_flow(r.property) == Flag::Raised {
                    p.flow_conditions.0 += 1;
                } else if matches!(
                    r.property,
                    SyntaxProperty::BindingId
                        | SyntaxProperty::BindingKind
                        | SyntaxProperty::BindingState
                        | SyntaxProperty::BindingAccess
                        | SyntaxProperty::BindingReads
                        | SyntaxProperty::BindingValueReads
                        | SyntaxProperty::BindingDepth
                        | SyntaxProperty::BindingWrites
                        | SyntaxProperty::BindingDeclaration
                        | SyntaxProperty::BindingTarget
                        | SyntaxProperty::ScopeId
                        | SyntaxProperty::QualifiedName
                ) {
                    p.semantic_conditions.0 += 1;
                }
            }
        }
    }
    let (mut unscr, mut tokr, mut unkey, mut descr, mut cfgr) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (ri, p) in rp.iter().enumerate() {
        prof.token_root_clauses.0 += p.token_root_clauses.0;
        prof.keyed_sibling_edges.0 += p.keyed_sibling_edges.0;
        prof.unkeyed_sibling_edges.0 += p.unkeyed_sibling_edges.0;
        prof.descendant_edges.0 += p.descendant_edges.0;
        prof.ancestor_edges.0 += p.ancestor_edges.0;
        let ro = RuleOrdinal(ri);
        if hu[ri] == Flag::Raised {
            unscr.push(ro);
        }
        if p.token_root_clauses.0 > 0 {
            tokr.push(ro);
        }
        if p.unkeyed_sibling_edges.0 > 0 {
            unkey.push(ro);
        }
        if p.descendant_edges.0 > 0 {
            descr.push(ro);
        }
        if hc[ri] == Flag::Raised {
            cfgr.push(ro);
        }
    }
    prof.clause_owners = owners.into_boxed_slice();
    prof.unscreened_rules = unscr.into_boxed_slice();
    prof.token_root_rules = tokr.into_boxed_slice();
    prof.unkeyed_sibling_rules = unkey.into_boxed_slice();
    prof.descendant_rules = descr.into_boxed_slice();
    prof.cfg_rules = cfgr.into_boxed_slice();
    prof.rule_profiles = rp.into_boxed_slice();
    prof
}
