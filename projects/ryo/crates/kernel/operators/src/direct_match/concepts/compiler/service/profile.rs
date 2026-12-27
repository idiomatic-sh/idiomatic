//! Static RyoQL cost profile (`EXPLAIN`) builder for compiled packs.

use super::super::constants::HIGH_FANOUT_LIMIT;
use super::super::types::DraftClause;
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::CapturePattern;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape, ConditionRegex};
use crate::direct_match::schema::{
    ClauseId, ClauseOwner, CompiledClause, CompiledCondition, KindFanout, ProgramProfile,
    RuleOrdinal,
};
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{EdgeKey, MatchElement, MatchPlan, Navigation, PlanProfile};
use ryo_table::table::types::Count;

/// Per-rule profile accumulator tracking rule-level cost counters and unscreened/CFG presence.
struct RuleProfileTrack {
    /// Static cost profile for this rule.
    profile: PlanProfile,
    /// Raised if at least one clause in this rule has no pre-parse or file screens.
    unscreened: Flag,
    /// Raised if at least one clause in this rule requires CFG analysis.
    cfg: Flag,
}

/// Stateful profile accumulator with a reusable edge traversal stack.
struct ProfileBuilder<'a> {
    /// Pack-level aggregate profile being populated.
    prof: ProgramProfile,
    /// Per-rule profile trackers indexed by rule ordinal.
    rule_tracks: Vec<RuleProfileTrack>,
    /// Clause-to-rule ownership table.
    owners: Vec<ClauseOwner>,
    /// Reusable edge-slice traversal stack.
    edge_stack: Vec<&'a [CompiledEdge]>,
}

impl<'a> ProfileBuilder<'a> {
    /// Iteratively tallies pushed predicates, regexes, and structural edge kinds for `root`.
    fn tally_shape(&mut self, root: &'a CompiledShape, rule_idx: usize) {
        let Some(track) = self.rule_tracks.get_mut(rule_idx) else {
            return;
        };
        let profile = &mut track.profile;
        self.prof.pushed_fact_predicates.0 += root.fact_tests.len()
            + root.fact_or_tests.len()
            + root.join_tests.len()
            + root.field_index_tests.len();
        profile.regex_predicates.0 += root.matches.len()
            + root.excludes.len()
            + usize::from(matches!(root.capture_pattern, CapturePattern::Group(_)));
        self.edge_stack.clear();
        if self.edge_stack.capacity() > 64 {
            self.edge_stack.shrink_to(64);
        }
        if !root.edges.is_empty() {
            self.edge_stack.push(&root.edges);
        }
        while let Some(edges) = self.edge_stack.pop() {
            let Some((edge, rest)) = edges.split_first() else {
                continue;
            };
            if !rest.is_empty() {
                self.edge_stack.push(rest);
            }
            if edge.target.element != MatchElement::Node {
                profile.token_edges.0 += 1;
            }
            match edge.navigation {
                Navigation::After | Navigation::Before => {
                    if matches!(edge.key, EdgeKey::Equal { .. }) {
                        profile.keyed_sibling_edges.0 += 1;
                    } else {
                        profile.unkeyed_sibling_edges.0 += 1;
                    }
                }
                Navigation::Descendant => profile.descendant_edges.0 += 1,
                Navigation::Parent | Navigation::Nearest | Navigation::Ancestor => {
                    profile.ancestor_edges.0 += 1;
                }
                Navigation::Field(_)
                | Navigation::Child
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Leading
                | Navigation::Next
                | Navigation::Declaration
                | Navigation::Shadowed => {}
            }
            let target = &edge.target;
            self.prof.pushed_fact_predicates.0 += target.fact_tests.len()
                + target.fact_or_tests.len()
                + target.join_tests.len()
                + target.field_index_tests.len();
            profile.regex_predicates.0 += target.matches.len()
                + target.excludes.len()
                + usize::from(matches!(target.capture_pattern, CapturePattern::Group(_)));
            if !target.edges.is_empty() {
                self.edge_stack.push(&target.edges);
            }
        }
    }

    /// Accumulates per-clause and per-rule profile counters for a single compiled draft clause.
    fn accumulate_draft(&mut self, draft: &'a DraftClause) {
        let clause = &draft.clause;
        let rule_idx = clause.rule.0;
        let Some(track) = self.rule_tracks.get_mut(rule_idx) else {
            return;
        };
        self.owners.push(ClauseOwner {
            rule: clause.rule,
            clause_in_rule: clause.clause_in_rule,
        });
        if clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
        {
            self.prof.unscreened_clauses.0 += 1;
            track.unscreened = Flag::Raised;
        } else {
            self.prof.screened_clauses.0 += 1;
        }
        if draft.root.element != MatchElement::Node {
            track.profile.token_root_clauses.0 += 1;
        }
        if clause.needs_tokens == Flag::Raised {
            self.prof.token_needing_clauses.0 += 1;
        }
        if clause.needs_cfg == Flag::Raised {
            self.prof.cfg_needing_clauses.0 += 1;
            track.cfg = Flag::Raised;
        }
        if clause.has_window == Flag::Raised {
            self.prof.window_clauses.0 += 1;
        }
        track.profile.or_groups.0 += clause.file_or_groups.len() + clause.or_groups.len();
        for cond in all_clause_conditions(clause) {
            if !cond.reads.is_empty() {
                self.prof.unpushed_fact_predicates.0 += 1;
            }
            if matches!(cond.regex, ConditionRegex::Pattern(_)) {
                track.profile.regex_predicates.0 += 1;
            }
            if classify::has_win(&cond.condition.left) == Flag::Raised
                || classify::has_win(&cond.condition.right) == Flag::Raised
            {
                track.profile.window_conditions.0 += 1;
            }
        }
        for read in all_clause_conditions(clause).flat_map(|cond| cond.reads.iter()) {
            if classify::is_flow(read.property) == Flag::Raised {
                track.profile.flow_conditions.0 += 1;
            } else if is_semantic_fact(read.property) == Flag::Raised {
                track.profile.semantic_conditions.0 += 1;
            } else {
                // Non-flow, non-semantic fact reads are tracked by unpushed_fact_predicates.
            }
        }
        self.tally_shape(&draft.root, rule_idx);
    }
}

/// Builds the top-`HIGH_FANOUT_LIMIT` kind fanout summary from kind buckets.
fn build_high_fanout_kinds(by_kind: &[Vec<ClauseId>]) -> Box<[KindFanout]> {
    let mut fanout_vec: Vec<KindFanout> = by_kind
        .iter()
        .enumerate()
        .filter_map(|(kind_idx, bucket)| {
            let total = bucket.len();
            if total == 0 {
                return None;
            }
            let code = u16::try_from(kind_idx).ok()?;
            Some(KindFanout {
                kind: KindBits(code),
                clauses: Count(total),
            })
        })
        .collect();
    fanout_vec.sort_unstable_by(|lhs, rhs| {
        rhs.clauses
            .0
            .cmp(&lhs.clauses.0)
            .then_with(|| lhs.kind.cmp(&rhs.kind))
    });
    fanout_vec.truncate(HIGH_FANOUT_LIMIT);
    fanout_vec.into_boxed_slice()
}

/// Returns [`Flag::Raised`] if `prop` is a semantic binding or scope fact property.
const fn is_semantic_fact(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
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
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns an iterator over all conditions of `clause` across top-level and OR-group branches.
fn all_clause_conditions(clause: &CompiledClause) -> impl Iterator<Item = &CompiledCondition> {
    clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    )
}

/// Builds the static `ProgramProfile` (`EXPLAIN`) summary for a compiled pack.
pub(super) fn build_profile(
    plans: &[MatchPlan],
    drafts: &[DraftClause],
    by_kind: &[Vec<ClauseId>],
    tok_by_kind: &[Vec<ClauseId>],
    any_tok: &[ClauseId],
) -> ProgramProfile {
    let max_fanout = by_kind
        .iter()
        .map(Vec::len)
        .chain(
            tok_by_kind
                .iter()
                .map(|bucket| bucket.len() + any_tok.len()),
        )
        .chain([any_tok.len()])
        .max()
        .unwrap_or(0);
    let init_prof = ProgramProfile {
        rules: Count(plans.len()),
        clauses: Count(drafts.len()),
        max_anchor_fanout: Count(max_fanout),
        high_fanout_kinds: build_high_fanout_kinds(by_kind),
        ..ProgramProfile::empty()
    };
    let init_rule_tracks: Vec<RuleProfileTrack> = plans
        .iter()
        .map(|plan| RuleProfileTrack {
            profile: PlanProfile {
                clauses: (1 + plan.alternatives.len()).into(),
                ..PlanProfile::empty()
            },
            unscreened: Flag::Lowered,
            cfg: Flag::Lowered,
        })
        .collect();
    let mut builder = ProfileBuilder {
        prof: init_prof,
        rule_tracks: init_rule_tracks,
        owners: Vec::with_capacity(drafts.len()),
        edge_stack: Vec::with_capacity(16),
    };
    for draft in drafts {
        builder.accumulate_draft(draft);
    }
    let mut prof = builder.prof;
    let rule_tracks = builder.rule_tracks;
    let owners = builder.owners;
    let mut unscr = Vec::with_capacity(rule_tracks.len());
    let mut tokr = Vec::with_capacity(rule_tracks.len());
    let mut unkey = Vec::with_capacity(rule_tracks.len());
    let mut descr = Vec::with_capacity(rule_tracks.len());
    let mut cfgr = Vec::with_capacity(rule_tracks.len());
    let mut rule_profiles = Vec::with_capacity(rule_tracks.len());
    for (rule_idx, track) in rule_tracks.into_iter().enumerate() {
        let rule_prof = track.profile;
        prof.token_root_clauses.0 += rule_prof.token_root_clauses.0;
        prof.keyed_sibling_edges.0 += rule_prof.keyed_sibling_edges.0;
        prof.unkeyed_sibling_edges.0 += rule_prof.unkeyed_sibling_edges.0;
        prof.descendant_edges.0 += rule_prof.descendant_edges.0;
        prof.ancestor_edges.0 += rule_prof.ancestor_edges.0;
        let rule_ord = RuleOrdinal(rule_idx);
        if track.unscreened == Flag::Raised {
            unscr.push(rule_ord);
        }
        if rule_prof.token_root_clauses.0 > 0 {
            tokr.push(rule_ord);
        }
        if rule_prof.unkeyed_sibling_edges.0 > 0 {
            unkey.push(rule_ord);
        }
        if rule_prof.descendant_edges.0 > 0 {
            descr.push(rule_ord);
        }
        if track.cfg == Flag::Raised {
            cfgr.push(rule_ord);
        }
        rule_profiles.push(rule_prof);
    }
    prof.clause_owners = owners.into_boxed_slice();
    prof.unscreened_rules = unscr.into_boxed_slice();
    prof.token_root_rules = tokr.into_boxed_slice();
    prof.unkeyed_sibling_rules = unkey.into_boxed_slice();
    prof.descendant_rules = descr.into_boxed_slice();
    prof.cfg_rules = cfgr.into_boxed_slice();
    prof.rule_profiles = rule_profiles.into_boxed_slice();
    prof
}
