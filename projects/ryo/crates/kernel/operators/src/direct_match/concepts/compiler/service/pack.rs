//! Pack-wide clause assembly, trie/gate wiring, and `DirectProgram` construction.

use super::super::constants::{
    GROUP_AUDIT, GROUP_DISABLE, GROUP_DISABLE_FLAT, GROUP_DISABLE_SPAN, GROUP_ENABLE, GROUP_FILE,
    GROUP_FILE_ANY, GROUP_LINES, GROUP_LIST, GROUP_NAME, GROUP_NEXT, GROUP_PREV, GROUP_SAME,
    GROUP_SPAN,
};
use super::super::types::{
    AdmitTables, CommentSpec, CompilerStr, DraftClause, KindCodeKey, PackState, PrimarySortKey,
    PrimaryTier,
};
use super::{
    clause, gates, gates_fast_gate, profile, regex_opt, screening, screening_admit,
    screening_policy, trie, vm,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseSet, EdgeId, TrieNode, VmOp};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CaptureGroupSlot, ClauseId, CommentDirectiveGrammar, CompiledClause, DirectProgram,
    DirectiveGroups, RegexScreen, RegexScreenEntry, RuleOrdinal, ScreenId, TokenRootPresence,
};
use regex::bytes::Regex;
use ryo_language::{Flag, GrammarClosure, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchElement, MatchExtent, MatchPlan};
use ryo_table::table::types::Count;
use std::iter;

fn primary_sort_key(d: &DraftClause) -> PrimarySortKey {
    if d.root.element == MatchElement::Node && d.root.kinds.len() == 1 {
        PrimarySortKey {
            tier: PrimaryTier(0),
            kind: KindCodeKey(u16::from(d.root.kinds[0])),
            rule: d.clause.rule,
            clause_in_rule: d.clause.clause_in_rule,
        }
    } else if d.root.element == MatchElement::Node && !d.root.kinds.is_empty() {
        PrimarySortKey {
            tier: PrimaryTier(1),
            kind: KindCodeKey(u16::from(d.root.kinds[0])),
            rule: d.clause.rule,
            clause_in_rule: d.clause.clause_in_rule,
        }
    } else if d.root.element == MatchElement::Node {
        PrimarySortKey {
            tier: PrimaryTier(2),
            kind: KindCodeKey(u16::MAX),
            rule: d.clause.rule,
            clause_in_rule: d.clause.clause_in_rule,
        }
    } else {
        PrimarySortKey {
            tier: PrimaryTier(3),
            kind: KindCodeKey(u16::MAX),
            rule: d.clause.rule,
            clause_in_rule: d.clause.clause_in_rule,
        }
    }
}

pub(super) fn compile_pack(
    grammar: &[GrammarClosure],
    plans: &[MatchPlan],
) -> Result<DirectProgram, DirectCompileError> {
    let mut st = PackState {
        needles: Vec::new(),
        regexes: Vec::new(),
        comment_spec: CommentSpec::Absent,
        next_edge: EdgeId(1),
    };
    let mut max_kind = Count(
        grammar
            .iter()
            .map(|g| usize::from(g.root) + 1)
            .max()
            .unwrap_or(0),
    );
    let mut drafts: Vec<DraftClause> = Vec::new();
    for (rule, plan) in plans.iter().enumerate() {
        for (local_idx, raw) in iter::once(&plan.first)
            .chain(&plan.alternatives)
            .enumerate()
        {
            if drafts.len() >= usize::from(u16::MAX) {
                return Err(DirectCompileError::InvalidCapture);
            }
            drafts.push(clause::compile_clause(
                RuleOrdinal(rule),
                Count(local_idx),
                raw,
                &mut st,
                &mut max_kind,
            )?);
        }
    }
    drafts.sort_by_key(primary_sort_key);

    let mut by_kind = vec![Vec::new(); max_kind.0];
    let mut emit_by_kind = vec![Vec::new(); max_kind.0];
    let mut exclude_by_kind = vec![Vec::new(); max_kind.0];
    let mut rule_exclude_clauses: Vec<Vec<ClauseId>> = vec![Vec::new(); plans.len()];
    let (mut tok_by_kind, mut any_tok) = (vec![Vec::new(); max_kind.0], Vec::new());
    let mut file_clauses = Vec::new();
    let mut line_clauses = Vec::new();
    for (i, d) in drafts.iter().enumerate() {
        let id = ClauseId(i);
        let is_exclude = matches!(
            d.clause.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        );
        if is_exclude {
            rule_exclude_clauses[d.clause.rule.0].push(id);
        }
        match d.root.element {
            MatchElement::File => {
                file_clauses.push(id);
                continue;
            }
            MatchElement::Line => {
                line_clauses.push(id);
                continue;
            }
            MatchElement::Node | MatchElement::Element => {
                if d.root.kinds.is_empty() {
                    return Err(DirectCompileError::WildcardRoot);
                }
            }
            MatchElement::Token => {}
        }
        if matches!(d.root.element, MatchElement::Node | MatchElement::Element) {
            for &k in &d.root.kinds {
                let kidx = usize::from(u16::from(k));
                if let Some(b) = by_kind.get_mut(kidx) {
                    b.push(id);
                }
                let target = if is_exclude {
                    &mut exclude_by_kind
                } else {
                    &mut emit_by_kind
                };
                if let Some(b) = target.get_mut(kidx) {
                    b.push(id);
                }
            }
        }
        if matches!(d.root.element, MatchElement::Token | MatchElement::Element) {
            if d.root.kinds.is_empty() {
                any_tok.push(id);
            } else {
                for &k in &d.root.kinds {
                    if let Some(b) = tok_by_kind.get_mut(usize::from(u16::from(k))) {
                        b.push(id);
                    }
                }
            }
        }
    }
    gates::build_descent(grammar, max_kind, &mut drafts);
    let mut built = trie::build_all_tries(&drafts, &emit_by_kind, &exclude_by_kind, max_kind);
    let prog_profile = profile::build_profile(plans, &drafts, &by_kind, &tok_by_kind, &any_tok);
    let fast_gates = drafts
        .iter()
        .zip(&built.fully_text_indexed)
        .map(|(d, &text_idx)| gates_fast_gate::compute_fast_gate(d, text_idx))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    for node in &mut built.arena {
        if let TrieNode::SingleLeaf { cid, gate, .. } = node {
            *gate = fast_gates[usize::from(*cid)];
        }
    }

    let regex_entries: Vec<RegexScreenEntry> = st
        .regexes
        .iter()
        .map(regex_opt::compile_regex_screen_entry)
        .collect::<Result<Vec<_>, _>>()?;

    let has_unscreened_file = drafts.iter().any(|d| {
        let c = &d.clause;
        c.literal_groups.is_empty()
            && c.regex_ids.is_empty()
            && c.file_guards.is_empty()
            && c.file_or_groups.is_empty()
    });
    if has_unscreened_file {
        let kind_all_screened: Vec<Flag> = by_kind
            .iter()
            .map(|bucket| {
                if !bucket.is_empty()
                    && bucket
                        .iter()
                        .all(|id| !drafts[id.0].clause.literal_groups.is_empty())
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            })
            .collect();
        let unscreened_needs_cfg = drafts.iter().any(|d| {
            let c = &d.clause;
            c.literal_groups.is_empty()
                && c.regex_ids.is_empty()
                && c.file_guards.is_empty()
                && c.file_or_groups.is_empty()
                && c.needs_cfg == Flag::Raised
        });
        let unscreened_needs_tokens = drafts.iter().any(|d| {
            let c = &d.clause;
            c.literal_groups.is_empty()
                && c.regex_ids.is_empty()
                && c.file_guards.is_empty()
                && c.file_or_groups.is_empty()
                && c.needs_tokens == Flag::Raised
        });
        for (d, &is_text) in drafts.iter_mut().zip(&built.fully_text_indexed) {
            let c = &mut d.clause;
            let skips_whole_kind = d.root.element == MatchElement::Node
                && d.root.kinds.iter().any(|&k| {
                    kind_all_screened
                        .get(usize::from(u16::from(k)))
                        .copied()
                        == Some(Flag::Raised)
                });
            let keeps_heavy_fact_screen = d.root.element == MatchElement::Node
                && d.root.edges.iter().any(|e| {
                    e.target.fact_tests.iter().any(|ft| {
                        matches!(
                            ft.property,
                            SyntaxProperty::BindingTarget
                                | SyntaxProperty::PatternStatus
                                | SyntaxProperty::PatternIssue
                                | SyntaxProperty::PatternClass
                                | SyntaxProperty::PatternCharacter
                                | SyntaxProperty::PatternReference
                                | SyntaxProperty::PatternSequence
                        )
                    })
                });
            if d.root.element == MatchElement::Node
                && is_text == Flag::Raised
                && !skips_whole_kind
                && !keeps_heavy_fact_screen
                && (c.needs_cfg == Flag::Lowered || unscreened_needs_cfg)
                && (c.needs_tokens == Flag::Lowered || unscreened_needs_tokens)
            {
                c.literal_groups = Box::new([]);
            }
            if !c.regex_ids.is_empty()
                && d.root.element == MatchElement::Node
                && (c.needs_cfg == Flag::Lowered || unscreened_needs_cfg)
                && (c.needs_tokens == Flag::Lowered || unscreened_needs_tokens)
            {
                let tight_first_byte =
                    c.first_byte[0].count_ones() + c.first_byte[1].count_ones() <= 4;
                if tight_first_byte || is_text == Flag::Raised || !c.literal_groups.is_empty() {
                    c.regex_ids = Box::new([]);
                } else if c.needs_tokens == Flag::Lowered {
                    let kept: Vec<ScreenId> = c
                        .regex_ids
                        .iter()
                        .copied()
                        .filter(|id| {
                            !matches!(regex_entries.get(id.0), Some(RegexScreenEntry::General(_)))
                        })
                        .collect();
                    c.regex_ids = kept.into_boxed_slice();
                }
            }
        }
    }

    let mut clauses: Vec<CompiledClause> = Vec::with_capacity(drafts.len());
    for (idx, mut d) in drafts.into_iter().enumerate() {
        let pp = built.proven_parent[idx];
        let pf = built.proven_facts[idx];
        let pe = built.proven_edges[idx];
        let track_anc_all = if d.clause.anc_count_slots.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        d.clause.vm = vm::compile_vm(&d.root, pp, pf, pe, track_anc_all)?;
        d.clause.direct_emit = if matches!(d.clause.token_root, TokenRootPresence::NodeOnly)
            && d.root.element == MatchElement::Node
            && d.clause.uses_index == Flag::Lowered
            && d.clause.conditions.is_empty()
            && d.clause.or_groups.is_empty()
            && matches!(
                d.clause.vm.ops.as_ref(),
                [VmOp::CaptureWhole { reg: 0, slot }, VmOp::Emit] if *slot == Count(0)
            ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        d.clause.root_needles = d.root.required_needles;
        clauses.push(d.clause);
    }
    let directory_gate = screening_policy::compute_dir_gate(&clauses);

    let literal_screen = screening::compact_literal_screen(
        &st.needles,
        &mut clauses,
        if has_unscreened_file {
            Flag::Raised
        } else {
            Flag::Lowered
        },
    )?;
    let regex_screen = if regex_entries.is_empty() {
        RegexScreen::Disabled
    } else {
        RegexScreen::Patterns(regex_entries.into_boxed_slice())
    };
    let comment_grammar = match st.comment_spec {
        CommentSpec::Defined {
            directive: d,
            entry: e,
        } => {
            let directive = Regex::new(&d.0).map_err(|_| DirectCompileError::InvalidRegex)?;
            let entry = Regex::new(&e.0).map_err(|_| DirectCompileError::InvalidRegex)?;
            let find_group = |re: &Regex, wanted: CompilerStr<'_>| {
                re.capture_names()
                    .enumerate()
                    .find_map(|(idx, name)| (name == Some(wanted.0)).then_some(Count(idx)))
                    .map_or(CaptureGroupSlot::Absent, CaptureGroupSlot::Group)
            };
            let groups = DirectiveGroups {
                list: find_group(&directive, CompilerStr(GROUP_LIST)),
                name: find_group(&entry, CompilerStr(GROUP_NAME)),
                audit: find_group(&entry, CompilerStr(GROUP_AUDIT)),
                same: find_group(&directive, CompilerStr(GROUP_SAME)),
                next: find_group(&directive, CompilerStr(GROUP_NEXT)),
                prev: find_group(&directive, CompilerStr(GROUP_PREV)),
                lines: find_group(&directive, CompilerStr(GROUP_LINES)),
                file: find_group(&directive, CompilerStr(GROUP_FILE)),
                file_any: find_group(&directive, CompilerStr(GROUP_FILE_ANY)),
                disable: find_group(&directive, CompilerStr(GROUP_DISABLE)),
                disable_span: find_group(&directive, CompilerStr(GROUP_DISABLE_SPAN)),
                disable_flat: find_group(&directive, CompilerStr(GROUP_DISABLE_FLAT)),
                enable: find_group(&directive, CompilerStr(GROUP_ENABLE)),
                span: find_group(&directive, CompilerStr(GROUP_SPAN)),
            };
            CommentDirectiveGrammar::Active {
                directive,
                entry,
                groups,
            }
        }
        CommentSpec::Absent => CommentDirectiveGrammar::Unused,
    };

    let to_u16 = |id: ClauseId| u16::try_from(id.0).unwrap_or(u16::MAX);
    let kind_clause_sets: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|b| ClauseSet::from(b.iter().map(|&id| to_u16(id)).collect::<Vec<_>>()))
        .collect();
    let kind_token_sets: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|b| {
            ClauseSet::from(
                b.iter()
                    .filter(|&&id| clauses[id.0].root_needs_tokens == Flag::Raised)
                    .map(|&id| to_u16(id))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let kind_reuse_tok_sets: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|b| {
            ClauseSet::from(
                b.iter()
                    .filter(|&&id| clauses[id.0].reuses_root_tokens == Flag::Raised)
                    .map(|&id| to_u16(id))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let AdmitTables {
        file_guard_groups,
        screened_clauses,
        base_admit,
    } = screening_admit::build_admit_tables(
        &clauses,
        &built.arena,
        &emit_by_kind,
        &exclude_by_kind,
        &kind_clause_sets,
        &kind_token_sets,
        &kind_reuse_tok_sets,
    );

    Ok(DirectProgram {
        clauses: clauses.into_boxed_slice(),
        fast_gates,
        trie_arena: built.arena.into_boxed_slice(),
        kind_tries: built.kind_tries,
        exclude_kind_tries: built.exclude_kind_tries,
        rule_exclude_clauses: rule_exclude_clauses
            .into_iter()
            .map(Vec::into_boxed_slice)
            .collect(),
        token_by_kind: tok_by_kind.into_iter().map(Vec::into_boxed_slice).collect(),
        any_token_clauses: any_tok.into_boxed_slice(),
        file_clauses: file_clauses.into_boxed_slice(),
        line_clauses: line_clauses.into_boxed_slice(),
        file_guard_groups,
        screened_clauses,
        base_admit,
        directory_gate,
        literal_screen,
        regex_screen,
        comment_grammar,
        profile: prog_profile,
    })
}
