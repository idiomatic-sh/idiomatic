//! Static RyoQL cost profile (`EXPLAIN`) builder for compiled packs.

use super::super::constants::{HIGH_FANOUT_LIMIT, SHARED_PREFIX_LIMIT};
use super::super::types::DraftClause;
use super::super::types::local::{
    ClassifiedFirstStep, FirstStepOrder, PruneStats, RankedPrefixGroup, SharedPrefixBucket,
    SharedPrefixKey,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{CapturePattern, OpSpellingFilter};
use crate::direct_match::schema::internal::{
    ByteProfilePredicate, CompiledEdge, CompiledShape, ConditionRegex, LiteralLane, LiteralScreen,
    RegexScreen,
};
use crate::direct_match::schema::{
    ClauseId, ClauseOwner, CompiledClause, CompiledCondition, FirstStepSignature, KindFanout,
    ProgramProfile, RuleOrdinal, ScreenSummary, SharedPrefixGroup, TargetKindSummary,
};
use ryo_language::{FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    EdgeKey, MatchElement, MatchPlan, Navigation, PlanProfile, Seal,
};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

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
        if classify::has_window(clause.rows) == Flag::Raised {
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

/// Classifies the first structural or fact-read step executed from `root` alongside its total-order key.
fn classify_first_step(root: &CompiledShape) -> ClassifiedFirstStep {
    if let Some(first_fact) = root.fact_tests.first() {
        return ClassifiedFirstStep {
            signature: FirstStepSignature::RootFact(first_fact.property),
            order: FirstStepOrder::RootFact(first_fact.property),
        };
    }
    if let Some(first_or) = root.fact_or_tests.first().and_then(|group| group.first()) {
        return ClassifiedFirstStep {
            signature: FirstStepSignature::RootFact(first_or.property),
            order: FirstStepOrder::RootFact(first_or.property),
        };
    }
    if let Some(first_edge) = root.edges.first() {
        let target_kind = match first_edge.target.kinds.as_ref() {
            [only_kind] => TargetKindSummary::Single(*only_kind),
            _ => TargetKindSummary::AnyOrMulti,
        };
        let (axis, field) = match first_edge.navigation {
            Navigation::Field(code) => (Count(0), code),
            Navigation::Child => (Count(1), FieldCode::NO_FIELD),
            Navigation::Descendant => (Count(2), FieldCode::NO_FIELD),
            Navigation::Nearest => (Count(3), FieldCode::NO_FIELD),
            Navigation::Parent => (Count(4), FieldCode::NO_FIELD),
            Navigation::Ancestor => (Count(5), FieldCode::NO_FIELD),
            Navigation::After => (Count(6), FieldCode::NO_FIELD),
            Navigation::Before => (Count(7), FieldCode::NO_FIELD),
            Navigation::Prev => (Count(8), FieldCode::NO_FIELD),
            Navigation::Prior => (Count(9), FieldCode::NO_FIELD),
            Navigation::Leading => (Count(10), FieldCode::NO_FIELD),
            Navigation::Next => (Count(11), FieldCode::NO_FIELD),
            Navigation::Declaration => (Count(12), FieldCode::NO_FIELD),
            Navigation::Shadowed => (Count(13), FieldCode::NO_FIELD),
        };
        let (seal_tag, seal_count) = match first_edge.seal {
            Seal::Exists => (Count(0), Count(0)),
            Seal::Absent => (Count(1), Count(0)),
            Seal::Count(count) => (Count(2), count),
            Seal::MoreThan(count) => (Count(3), count),
            Seal::First => (Count(4), Count(0)),
            Seal::Last => (Count(5), Count(0)),
        };
        let element = match first_edge.target.element {
            MatchElement::Node => Count(0),
            MatchElement::Token => Count(1),
            MatchElement::Element => Count(2),
            MatchElement::File => Count(3),
            MatchElement::Line => Count(4),
        };
        return ClassifiedFirstStep {
            signature: FirstStepSignature::Edge {
                navigation: first_edge.navigation,
                seal: first_edge.seal,
                target_element: first_edge.target.element,
                target_kind,
            },
            order: FirstStepOrder::Edge {
                axis,
                field,
                seal_tag,
                seal_count,
                element,
                target_kind,
            },
        };
    }
    if !root.tags.is_empty() {
        return ClassifiedFirstStep {
            signature: FirstStepSignature::RootTag,
            order: FirstStepOrder::RootTag,
        };
    }
    if !root.source_one_of.is_empty() || !matches!(root.op_spellings, OpSpellingFilter::Any) {
        return ClassifiedFirstStep {
            signature: FirstStepSignature::RootTextOrOp,
            order: FirstStepOrder::RootTextOrOp,
        };
    }
    if !root.matches.is_empty() || !root.excludes.is_empty() {
        return ClassifiedFirstStep {
            signature: FirstStepSignature::RootRegex,
            order: FirstStepOrder::RootRegex,
        };
    }
    ClassifiedFirstStep {
        signature: FirstStepSignature::RootOnly,
        order: FirstStepOrder::RootOnly,
    }
}

/// Builds the top-`SHARED_PREFIX_LIMIT` `(root_kind, first_step, clause_count)` fusion groups.
fn build_shared_prefix_groups(
    drafts: &[DraftClause],
    by_kind: &[Vec<ClauseId>],
) -> Box<[SharedPrefixGroup]> {
    let mut counts: BTreeMap<SharedPrefixKey, SharedPrefixBucket> = BTreeMap::new();
    let entries = by_kind
        .iter()
        .enumerate()
        .filter(|(_, bucket)| bucket.len() >= 2)
        .filter_map(|(kind_idx, bucket)| match u16::try_from(kind_idx) {
            Ok(code) => Some((KindBits(code), bucket)),
            Err(_) => None,
        })
        .flat_map(|(root_kind, bucket)| bucket.iter().map(move |&cid| (root_kind, cid)));
    for (root_kind, cid) in entries {
        let Some(draft) = drafts.get(cid.0) else {
            continue;
        };
        let classified = classify_first_step(&draft.root);
        let key = SharedPrefixKey {
            root_kind,
            order: classified.order,
        };
        counts
            .entry(key)
            .or_insert(SharedPrefixBucket {
                first_step: classified.signature,
                clauses: Count(0),
            })
            .clauses
            .0 += 1;
    }
    let mut groups: Vec<RankedPrefixGroup> = counts
        .into_iter()
        .filter_map(|(key, bucket)| {
            (bucket.clauses.0 >= 2).then_some(RankedPrefixGroup {
                key,
                group: SharedPrefixGroup {
                    root_kind: key.root_kind,
                    first_step: bucket.first_step,
                    clause_count: bucket.clauses,
                },
            })
        })
        .collect();
    groups.sort_unstable_by(|lhs, rhs| {
        rhs.group
            .clause_count
            .0
            .cmp(&lhs.group.clause_count.0)
            .then_with(|| lhs.key.cmp(&rhs.key))
    });
    groups.truncate(SHARED_PREFIX_LIMIT);
    groups.into_iter().map(|entry| entry.group).collect()
}

/// Zeroed pruning counters used when `UnscreenedPackPruner` does not run.
pub(super) const fn empty_prune_stats() -> PruneStats {
    PruneStats {
        pruned_literal_clauses: Count(0),
        lazy_recovered_clauses: Count(0),
        pruned_regex_clauses: Count(0),
        pruned_literal_groups: Count(0),
        pruned_regex_refs: Count(0),
    }
}

/// Builds the final static [`ScreenSummary`] from post-pruning clauses, compiled screens, and pruner stats.
pub(super) fn build_screen_summary(
    clauses: &[CompiledClause],
    literal_screen: &LiteralScreen,
    regex_screen: &RegexScreen,
    prune_stats: PruneStats,
) -> ScreenSummary {
    let mut screened_clauses = 0_usize;
    let mut unscreened_clauses = 0_usize;
    for clause in clauses {
        if clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
        {
            unscreened_clauses += 1;
        } else {
            screened_clauses += 1;
        }
    }
    let (literal_lanes, literal_chunks, literal_single_bytes, literal_finders) =
        match literal_screen {
            LiteralScreen::Disabled => (0_usize, 0_usize, 0_usize, 0_usize),
            LiteralScreen::Automaton { chunks, lanes, .. } => {
                let single_bytes = lanes
                    .iter()
                    .filter(|lane| {
                        matches!(
                            lane,
                            LiteralLane::ByteProfile(ByteProfilePredicate::Byte(_))
                        )
                    })
                    .count();
                (lanes.len(), chunks.len(), single_bytes, 0_usize)
            }
        };
    let (general_regex_chunks, general_regex_patterns, ci_regex_chunks) = match regex_screen {
        RegexScreen::Disabled => (0_usize, 0_usize, 0_usize),
        RegexScreen::Patterns {
            entries, ci_chunks, ..
        } => {
            let general_pats = entries
                .iter()
                .filter(|entry| {
                    matches!(
                        entry,
                        crate::direct_match::schema::internal::RegexScreenEntry::General(_)
                    )
                })
                .count();
            (0_usize, general_pats, ci_chunks.len())
        }
    };
    ScreenSummary {
        screened_clauses: Count(screened_clauses),
        unscreened_clauses: Count(unscreened_clauses),
        literal_lanes: Count(literal_lanes),
        literal_chunks: Count(literal_chunks),
        literal_single_bytes: Count(literal_single_bytes),
        literal_finders: Count(literal_finders),
        general_regex_chunks: Count(general_regex_chunks),
        general_regex_patterns: Count(general_regex_patterns),
        ci_regex_chunks: Count(ci_regex_chunks),
        pruned_literal_clauses: prune_stats.pruned_literal_clauses,
        lazy_recovered_clauses: prune_stats.lazy_recovered_clauses,
        pruned_regex_clauses: prune_stats.pruned_regex_clauses,
        pruned_literal_groups: prune_stats.pruned_literal_groups,
        pruned_regex_refs: prune_stats.pruned_regex_refs,
    }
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
        shared_prefix_groups: build_shared_prefix_groups(drafts, by_kind),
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
