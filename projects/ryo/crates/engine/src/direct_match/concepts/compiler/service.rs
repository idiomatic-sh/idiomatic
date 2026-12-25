//! Compact pack compiler lowering `&[MatchPlan]` into a fused `DispatchTrie` `DirectProgram`.

mod conditions;
mod edge_order;
mod gates;
mod join_pushdown;
mod profile;
mod pushdown;
mod regex_opt;
mod screening;
mod shape;
mod trie;
mod vm;

use super::interface::CompilerServicePort;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CapturePattern, ClauseId, ClauseSet, CommentDirectiveGrammar, CompiledClause, CompiledShape,
    DescendBits, DirectProgram, DirectiveGroups, EdgeId, MaxByteOffset, RegexScreen, RuleOrdinal,
    ScreenId, TokenRootMeta, VmProgram,
};
use conditions::{compile_cond, compile_or_groups, cond_stage, validate_cond_regex};
use edge_order::{hoist_cheap_structural_guards, mark_row_independent_edges};
use gates::{build_descent, compute_fast_gate, derive_needles_and_flags, extract_max_end};
use instrumentation::{Instruments, PointName};
use join_pushdown::push_join_tests;
use profile::build_profile;
use pushdown::{push_single_slot_or_groups, push_text_op_tests, try_push_fact_test};
use regex::bytes::Regex;
use ryo_language::{Flag, GrammarClosure, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchClause, MatchCondition, MatchElement, MatchPlan, MatchProperty, MatchValue,
    Navigation, Seal, StructuralTest,
};
use ryo_table::table::types::Count;
use screening::{compile_policy, compute_dir_gate, is_unanchored_regex, screen_pos_regex};
use shape::{compile_shape, validate_shape};
use std::collections::BTreeSet;
use trie::build_all_tries;
use vm::compile_vm;

pub(super) struct CompilerService<I> {
    instruments: I,
}

impl<I: Instruments> CompilerService<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

pub(super) struct PackState {
    pub(super) needles: Vec<Box<[u8]>>,
    pub(super) regexes: Vec<Box<str>>,
    pub(super) comment_spec: Option<(Box<str>, Box<str>)>,
    pub(super) next_edge: EdgeId,
}

pub(super) struct ShapeCtx<'a> {
    pub(super) pack: &'a mut PackState,
    pub(super) max_kind: Count,
    pub(super) needs_tokens: Flag,
    pub(super) needs_cfg: Flag,
    pub(super) literal_groups: Vec<Box<[ScreenId]>>,
    pub(super) regex_ids: Vec<ScreenId>,
    pub(super) uses_index: Flag,
    pub(super) has_window: Flag,
}

impl<I: Instruments> CompilerServicePort for CompilerService<I> {
    fn compile(
        &self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<DirectProgram, DirectCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                compile_pack(grammar, plans)
            })
    }
}

pub(super) const fn flag(v: bool) -> Flag {
    if v { Flag::Raised } else { Flag::Lowered }
}

pub(super) const fn pos_seal(s: Seal) -> bool {
    matches!(
        s,
        Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
    ) || matches!(s, Seal::Count(n) if n.0 > 0)
}

pub(super) const fn bind_seal(s: Seal) -> bool {
    !matches!(s, Seal::Absent | Seal::Count(Count(0)))
}

pub(super) const fn is_flow(p: SyntaxProperty) -> bool {
    matches!(
        p,
        SyntaxProperty::FlowPath
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
    )
}

pub(super) const fn is_col(p: SyntaxProperty) -> bool {
    matches!(
        p,
        SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration
    )
}

pub(super) fn visit_val(v: &MatchValue, f: &mut impl FnMut(&MatchValue)) {
    f(v);
    match v {
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::CharLen(i) => visit_val(i, f),
        MatchValue::BitLength(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            visit_val(a, f);
            visit_val(b, f);
        }
        _ => {}
    }
}

pub(super) fn has_win(v: &MatchValue) -> bool {
    let mut hit = false;
    visit_val(v, &mut |x| {
        hit |= matches!(
            x,
            MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..)
        )
    });
    hit
}

pub(super) fn is_file_only(c: &MatchCondition) -> bool {
    let mut ok = true;
    let mut chk = |x: &MatchValue| {
        ok &= matches!(
            x,
            MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(_, MatchProperty::File)
                | MatchValue::StripPrefix(..)
                | MatchValue::StripSuffix(..)
                | MatchValue::CharLen(..)
                | MatchValue::BitLength(..)
                | MatchValue::Add(..)
                | MatchValue::Subtract(..)
        )
    };
    visit_val(&c.left, &mut chk);
    visit_val(&c.right, &mut chk);
    ok
}

fn shape_needs_ancestors(shape: &CompiledShape) -> bool {
    shape.edges.iter().any(|e| {
        matches!(
            e.navigation,
            Navigation::Parent
                | Navigation::Nearest
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        ) || shape_needs_ancestors(&e.target)
    })
}

pub(super) struct DraftClause {
    pub(super) clause: CompiledClause,
    pub(super) root: CompiledShape,
    pub(super) max_end: MaxByteOffset,
}

fn primary_sort_key(d: &DraftClause) -> (u8, u16, usize, usize) {
    if d.root.element == MatchElement::Node && d.root.kinds.len() == 1 {
        (0, u16::from(d.root.kinds[0]), d.clause.rule.0, d.clause.clause_in_rule.0)
    } else if d.root.element == MatchElement::Node && !d.root.kinds.is_empty() {
        (1, u16::from(d.root.kinds[0]), d.clause.rule.0, d.clause.clause_in_rule.0)
    } else if d.root.element == MatchElement::Node {
        (2, u16::MAX, d.clause.rule.0, d.clause.clause_in_rule.0)
    } else {
        (3, u16::MAX, d.clause.rule.0, d.clause.clause_in_rule.0)
    }
}

fn compile_pack(
    grammar: &[GrammarClosure],
    plans: &[MatchPlan],
) -> Result<DirectProgram, DirectCompileError> {
    let mut st = PackState {
        needles: Vec::new(),
        regexes: Vec::new(),
        comment_spec: None,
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
        for (local_idx, raw) in std::iter::once(&plan.first)
            .chain(&plan.alternatives)
            .enumerate()
        {
            if drafts.len() >= usize::from(u16::MAX) {
                return Err(DirectCompileError::InvalidCapture);
            }
            drafts.push(compile_clause(
                RuleOrdinal(rule),
                Count(local_idx),
                raw,
                &mut st,
                &mut max_kind,
            )?);
        }
    }
    // Contiguous-kind ClauseId ordering so each kind's clauses pack into 1-2 u64 words!
    drafts.sort_by_key(primary_sort_key);

    let (mut by_kind, mut any_kind) = (vec![Vec::new(); max_kind.0], Vec::new());
    let (mut tok_by_kind, mut any_tok) = (vec![Vec::new(); max_kind.0], Vec::new());
    for (i, d) in drafts.iter().enumerate() {
        let id = ClauseId(i);
        for (ok, by, any) in [
            (
                d.root.element != MatchElement::Token,
                &mut by_kind,
                &mut any_kind,
            ),
            (
                d.root.element != MatchElement::Node,
                &mut tok_by_kind,
                &mut any_tok,
            ),
        ] {
            if !ok {
                continue;
            }
            if d.root.kinds.is_empty() {
                any.push(id);
            } else {
                for &k in &d.root.kinds {
                    if let Some(b) = by.get_mut(usize::from(u16::from(k))) {
                        b.push(id);
                    }
                }
            }
        }
    }
    build_descent(grammar, max_kind, &mut drafts);
    let mut built = build_all_tries(&drafts, &by_kind, &any_kind, max_kind);
    let profile = build_profile(plans, &drafts, &by_kind, &any_kind, &tok_by_kind, &any_tok);
    let fast_gates = drafts
        .iter()
        .zip(&built.fully_text_indexed)
        .map(|(d, &text_idx)| compute_fast_gate(d, text_idx))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    for node in &mut built.arena {
        if let crate::direct_match::schema::TrieNode::SingleLeaf { cid, gate, .. } = node {
            *gate = fast_gates[usize::from(*cid)];
        }
    }

    // Targeted Aho-Corasick screening: when unscreened clauses force parsing every file,
    // skip literal screening for clauses already behind O(1) DispatchTrie text/op/field switches.
    let has_unscreened_file = drafts.iter().any(|d| {
        let c = &d.clause;
        c.literal_groups.is_empty()
            && c.regex_ids.is_empty()
            && c.file_guards.is_empty()
            && c.file_or_groups.is_empty()
    });
    if has_unscreened_file {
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
            if is_text == Flag::Raised
                && c.regex_ids.is_empty()
                && (c.needs_cfg == Flag::Lowered || unscreened_needs_cfg)
                && (c.needs_tokens == Flag::Lowered || unscreened_needs_tokens)
            {
                c.literal_groups = Box::new([]);
            }
            let tight_first_byte = c.first_byte[0].count_ones() + c.first_byte[1].count_ones() <= 4;
            if tight_first_byte
                && d.root.element == MatchElement::Node
                && (c.needs_cfg == Flag::Lowered || unscreened_needs_cfg)
                && (c.needs_tokens == Flag::Lowered || unscreened_needs_tokens)
            {
                c.regex_ids = Box::new([]);
            }
        }
    }

    // Lower each clause's final VM bytecode AFTER `build_descent` populates `skip_descend_mask`,
    // then drop `CompiledShape` completely so `DirectProgram` carries zero compiler tree at runtime.
    let mut clauses: Vec<CompiledClause> = Vec::with_capacity(drafts.len());
    for mut d in drafts {
        d.clause.vm = compile_vm(&d.root)?;
        d.clause.root_needles = d.root.required_needles;
        clauses.push(d.clause);
    }
    let directory_gate = compute_dir_gate(&clauses);

    let literal_screen = screening::compact_literal_screen(&st.needles, &mut clauses)?;
    let regex_screen = if st.regexes.is_empty() {
        RegexScreen::Disabled
    } else {
        RegexScreen::Patterns(
            st.regexes
                .iter()
                .map(|p| screening::compile_regex_screen_entry(p))
                .collect::<Result<Vec<_>, _>>()?
                .into_boxed_slice(),
        )
    };
    let comment_grammar = match st.comment_spec {
        Some((d, e)) => {
            let directive = Regex::new(&d).map_err(|_e| DirectCompileError::InvalidRegex)?;
            let entry = Regex::new(&e).map_err(|_e| DirectCompileError::InvalidRegex)?;
            let find_group = |re: &Regex, wanted: &str| {
                re.capture_names()
                    .enumerate()
                    .find_map(|(idx, name)| (name == Some(wanted)).then_some(Count(idx)))
            };
            let groups = DirectiveGroups {
                list: find_group(&directive, "list"),
                name: find_group(&entry, "name"),
                same: find_group(&directive, "same"),
                next: find_group(&directive, "next"),
                file: find_group(&directive, "file"),
                disable: find_group(&directive, "disable"),
                enable: find_group(&directive, "enable"),
            };
            CommentDirectiveGrammar::Active {
                directive,
                entry,
                groups,
            }
        }
        None => CommentDirectiveGrammar::Unused,
    };

    let to_u16 = |id: ClauseId| u16::try_from(id.0).unwrap_or(u16::MAX);
    let kind_clause_sets: Box<[ClauseSet]> = by_kind
        .iter()
        .map(|b| ClauseSet::from_ids(b.iter().map(|&id| to_u16(id)).collect()))
        .collect();
    let kind_token_sets: Box<[ClauseSet]> = by_kind
        .iter()
        .map(|b| {
            ClauseSet::from_ids(
                b.iter()
                    .filter(|&&id| clauses[id.0].root_needs_tokens == Flag::Raised)
                    .map(|&id| to_u16(id))
                    .collect(),
            )
        })
        .collect();
    let kind_reuse_tok_sets: Box<[ClauseSet]> = by_kind
        .iter()
        .map(|b| {
            ClauseSet::from_ids(
                b.iter()
                    .filter(|&&id| clauses[id.0].reuses_root_tokens == Flag::Raised)
                    .map(|&id| to_u16(id))
                    .collect(),
            )
        })
        .collect();
    let any_kind_set = ClauseSet::from_ids(any_kind.iter().map(|&id| to_u16(id)).collect());
    let any_kind_tok_set = ClauseSet::from_ids(
        any_kind
            .iter()
            .filter(|&&id| clauses[id.0].root_needs_tokens == Flag::Raised)
            .map(|&id| to_u16(id))
            .collect(),
    );
    let any_kind_reuse_tok_set = ClauseSet::from_ids(
        any_kind
            .iter()
            .filter(|&&id| clauses[id.0].reuses_root_tokens == Flag::Raised)
            .map(|&id| to_u16(id))
            .collect(),
    );

    Ok(DirectProgram {
        clauses: clauses.into_boxed_slice(),
        fast_gates,
        trie_arena: built.arena.into_boxed_slice(),
        kind_tries: built.kind_tries,
        kind_clause_sets,
        kind_token_sets,
        kind_reuse_tok_sets,
        any_kind_trie: built.any_kind_trie,
        any_kind_set,
        any_kind_tok_set,
        any_kind_reuse_tok_set,
        token_by_kind: tok_by_kind.into_iter().map(Vec::into_boxed_slice).collect(),
        any_token_clauses: any_tok.into_boxed_slice(),
        directory_gate,
        literal_screen,
        regex_screen,
        comment_grammar,
        profile,
    })
}

fn compile_clause(
    rule: RuleOrdinal,
    clause_in_rule: Count,
    clause: &MatchClause,
    st: &mut PackState,
    max_kind: &mut Count,
) -> Result<DraftClause, DirectCompileError> {
    let mut has_w = false;
    let mut uses_idx = false;
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|g| g.0.iter().flat_map(|b| b.iter())),
    ) {
        has_w |= has_win(&cond.left) || has_win(&cond.right);
        let mut chk = |v: &MatchValue| {
            uses_idx |= matches!(v, MatchValue::Read(_, MatchProperty::FieldIndex));
        };
        visit_val(&cond.left, &mut chk);
        visit_val(&cond.right, &mut chk);
    }
    let mut ctx = ShapeCtx {
        pack: st,
        max_kind: *max_kind,
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        literal_groups: Vec::new(),
        regex_ids: Vec::new(),
        uses_index: flag(uses_idx),
        has_window: flag(has_w),
    };
    let mut root = compile_shape(&clause.root, &mut ctx, Flag::Raised, Flag::Raised)?;
    *max_kind = ctx.max_kind;
    let ShapeCtx {
        needs_tokens,
        mut needs_cfg,
        mut literal_groups,
        regex_ids,
        ..
    } = ctx;
    let mut seen = BTreeSet::new();
    let outer = BTreeSet::new();
    validate_shape(&root, &mut seen, &outer)?;
    let (mut file_guards, mut raw_conditions, mut col_slots) =
        (Vec::new(), Vec::new(), BTreeSet::new());
    for cond in &clause.conditions {
        validate_cond_regex(&clause.root, cond)?;
        let c = compile_cond(cond)?;
        for r in &c.reads {
            if is_flow(r.property) {
                needs_cfg = Flag::Raised;
            }
            if is_col(r.property) {
                let _ = col_slots.insert(r.slot);
            }
        }
        if is_file_only(cond) {
            file_guards.push(c);
        } else {
            if cond.comparison == Comparison::Matches
                && matches!(
                    cond.left,
                    MatchValue::Read(_, MatchProperty::Text | MatchProperty::Op)
                )
                && let MatchValue::Bytes(pat) = &cond.right
            {
                screen_pos_regex(pat.as_ref(), None, &mut st.needles, &mut literal_groups);
            }
            raw_conditions.push(c);
        }
    }
    let (file_or_groups, mut or_groups) =
        compile_or_groups(&clause.root, &clause.or_groups, &mut needs_cfg)?;
    for og in &or_groups {
        for br in &og.0 {
            for c in br {
                for r in &c.reads {
                    if is_col(r.property) {
                        let _ = col_slots.insert(r.slot);
                    }
                }
            }
        }
    }
    let mut conditions = Vec::with_capacity(raw_conditions.len());
    for c in raw_conditions {
        let expands_slot = c.reads.iter().any(|r| col_slots.contains(&r.slot));
        if try_push_fact_test(&mut root, &c) == Flag::Raised && !expands_slot {
            continue;
        }
        conditions.push(c);
    }
    push_text_op_tests(&mut root, &mut conditions, &col_slots);
    push_single_slot_or_groups(&mut root, &mut or_groups, &col_slots);
    push_join_tests(&mut root, &mut conditions, &col_slots);
    hoist_cheap_structural_guards(&mut root, flag(has_w));
    mark_row_independent_edges(&mut root);
    conditions.sort_by_key(|c| cond_stage(c, &col_slots));
    let policy = compile_policy(&clause.suppression, st)?;
    let max_root_end = extract_max_end(&root, &conditions);
    let root_capture_unanchored = clause
        .root
        .tests
        .iter()
        .find_map(|t| match t {
            StructuralTest::Capture(p) => Some(is_unanchored_regex(p.as_ref())),
            _ => None,
        })
        .unwrap_or(Flag::Lowered);
    let (toks, first_byte) = derive_needles_and_flags(&mut root);
    let reuses_root_tokens = flag(root.edges.iter().any(|e| {
        e.target.element != MatchElement::Node
            && e.target.edges.iter().any(|se| {
                matches!(
                    se.navigation,
                    Navigation::After
                        | Navigation::Before
                        | Navigation::Prev
                        | Navigation::Prior
                        | Navigation::Next
                        | Navigation::Leading
                )
            })
    }));
    let token_root = (root.element != MatchElement::Node).then(|| {
        let sib = root.edges.iter().any(|e| {
            matches!(
                e.navigation,
                Navigation::After
                    | Navigation::Before
                    | Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading
            )
        });
        let unanchored_regex = (root_capture_unanchored == Flag::Raised)
            .then(|| match &root.capture_pattern {
                CapturePattern::Group(re) => Some(re.clone()),
                _ => None,
            })
            .flatten();
        TokenRootMeta {
            kinds: root.kinds.clone(),
            whole_tokens: flag(root.uses_index == Flag::Raised || sib),
            unanchored_regex,
        }
    });
    let needs_ancestors = flag(uses_idx || shape_needs_ancestors(&root));
    Ok(DraftClause {
        clause: CompiledClause {
            rule,
            clause_in_rule,
            vm: VmProgram::default(),
            root_needles: Box::new([]),
            token_root,
            extent: clause.extent,
            file_guards: file_guards.into_boxed_slice(),
            file_or_groups: file_or_groups.into_boxed_slice(),
            conditions: conditions.into_boxed_slice(),
            or_groups: or_groups.into_boxed_slice(),
            policy,
            literal_groups: literal_groups.into_boxed_slice(),
            regex_ids: regex_ids.into_boxed_slice(),
            needs_tokens,
            needs_cfg,
            has_window: flag(has_w),
            uses_index: flag(uses_idx),
            first_byte,
            root_needs_tokens: toks,
            reuses_root_tokens,
            needs_ancestors,
            descend_bits: DescendBits::default(),
            descend_unknown: Flag::Lowered,
        },
        root,
        max_end: max_root_end,
    })
}
