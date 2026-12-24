//! Compile declarative `MatchPlan` packs into flat O(1) kind dispatch and pre-parse gates.

use super::interface::CompilerServicePort;
use crate::direct_match::schema::{
    ByteBitMask, CapturePattern, ClauseId, CommentDirectiveGrammar, CompiledClause,
    CompiledCondition, CompiledEdge, CompiledOrGroup, CompiledPolicy, CompiledShape,
    ConditionRegex, DirectCompileError, DirectProgram, DirectoryGate, EquiJoin, EquiJoinProperty,
    LineExact, LiteralScreen, MaxByteOffset, OpSpellingFilter, ProgramProfile, RegexScreen,
    RequiredNeedle, ScreenByteGuard, ScreenedRegex, SourceExact, is_file_only_condition,
    value_has_window,
};
use crate::direct_walk::schema::WalkAction;
use aho_corasick::{AhoCorasick, AhoCorasickKind};
use instrumentation::{Instruments, PointName};
use regex::bytes::Regex;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Capture, Class, Hir, HirKind, Look, Repetition};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, GrammarClosure, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchCondition,
    MatchElement, MatchPlan, MatchProperty, MatchValue, Navigation, PlanProfile, Seal, Series,
    StructuralMatch, StructuralTest,
};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// Measured pack compiler for `direct_match`.
pub(super) struct CompilerService<I> {
    /// Exclusive measurement kit.
    instruments: I,
}

impl<I: Instruments> CompilerService<I> {
    /// Bind the compiler to the caller's recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Shared pack-level accumulation across all compiled clauses.
#[derive(Default)]
struct PackState {
    /// Deduplicated literal needles for the Aho-Corasick pre-screen automaton.
    needles: Vec<Box<[u8]>>,
    /// Index of each distinct needle in `needles`.
    needle_ids: BTreeMap<Box<[u8]>, usize>,
    /// Deduplicated compiled file-level regexes for token-root pre-screening.
    regexes: Vec<ScreenedRegex>,
    /// Index of each distinct canonical file-level regex string in `regexes`.
    regex_ids: BTreeMap<String, usize>,
    /// Shared comment directive regex pair, if any clause uses comment directives.
    comment_spec: Option<(String, String)>,
}

impl PackState {
    /// Intern a required non-empty byte literal needle and return its pattern ID.
    fn intern_needle(&mut self, bytes: &[u8]) -> usize {
        if let Some(&id) = self.needle_ids.get(bytes) {
            return id;
        }
        let id = self.needles.len();
        let owned: Box<[u8]> = bytes.into();
        self.needles.push(owned.clone());
        let _prev = self.needle_ids.insert(owned, id);
        id
    }

    /// Intern a precompiled file-level regex pattern keyed by its canonical HIR string.
    fn intern_regex(&mut self, canonical: String, screened: ScreenedRegex) -> usize {
        if let Some(&id) = self.regex_ids.get(&canonical) {
            return id;
        }
        let id = self.regexes.len();
        self.regexes.push(screened);
        let _prev = self.regex_ids.insert(canonical, id);
        id
    }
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

/// Compile every `MatchPlan` and `GrammarClosure` into one immutable `DirectProgram`.
fn compile_pack(
    grammar: &[GrammarClosure],
    plans: &[MatchPlan],
) -> Result<DirectProgram, DirectCompileError> {
    let mut state = PackState::default();
    let mut clauses = Vec::new();
    let mut max_kind = grammar.len();

    for (rule, plan) in plans.iter().enumerate() {
        for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
            let compiled = compile_clause(rule, clause, &mut state, &mut max_kind)?;
            clauses.push(compiled);
        }
    }

    let mut by_kind_vecs: Vec<Vec<ClauseId>> = vec![Vec::new(); max_kind];
    let mut any_kind_clauses = Vec::new();
    let mut token_by_kind_vecs: Vec<Vec<ClauseId>> = vec![Vec::new(); max_kind];
    let mut any_token_clauses = Vec::new();
    let mut active_root_kinds: Vec<Flag> = vec![Flag::Lowered; max_kind];

    for (index, clause) in clauses.iter().enumerate() {
        let id = ClauseId(index);
        if clause.root.element != MatchElement::Token {
            if clause.root_kinds.is_empty() {
                any_kind_clauses.push(id);
            } else {
                for &kind in &clause.root_kinds {
                    let slot = usize::from(u16::from(kind));
                    if let Some(bucket) = by_kind_vecs.get_mut(slot) {
                        bucket.push(id);
                    }
                    if let Some(flag) = active_root_kinds.get_mut(slot) {
                        *flag = Flag::Raised;
                    }
                }
            }
        }
        if clause.root.element != MatchElement::Node {
            if clause.root_kinds.is_empty() {
                any_token_clauses.push(id);
            } else {
                for &kind in &clause.root_kinds {
                    let slot = usize::from(u16::from(kind));
                    if let Some(bucket) = token_by_kind_vecs.get_mut(slot) {
                        bucket.push(id);
                    }
                }
            }
        }
    }

    let has_token_roots = if !any_token_clauses.is_empty()
        || token_by_kind_vecs.iter().any(|bucket| !bucket.is_empty())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };

    let descend = build_descent_tables(
        grammar,
        max_kind,
        &active_root_kinds,
        &any_kind_clauses,
        has_token_roots,
        &mut clauses,
    );

    let directory_gate = compute_directory_gate(&clauses);
    let (literal_screen, regex_screen, comment_grammar) = build_screens(state)?;

    let profile = build_program_profile(
        plans,
        &clauses,
        &by_kind_vecs,
        &any_kind_clauses,
        &token_by_kind_vecs,
        &any_token_clauses,
    );

    Ok(DirectProgram {
        clauses: clauses.into_boxed_slice(),
        by_kind: by_kind_vecs
            .into_iter()
            .map(Vec::into_boxed_slice)
            .collect(),
        any_kind_clauses: any_kind_clauses.into_boxed_slice(),
        token_by_kind: token_by_kind_vecs
            .into_iter()
            .map(Vec::into_boxed_slice)
            .collect(),
        any_token_clauses: any_token_clauses.into_boxed_slice(),
        has_token_roots,
        descend: descend.into_boxed_slice(),
        directory_gate,
        literal_screen,
        regex_screen,
        comment_grammar,
        profile,
    })
}

/// Build the static `ProgramProfile` (`EXPLAIN`) for a compiled pack.
fn build_program_profile(
    plans: &[MatchPlan],
    clauses: &[CompiledClause],
    by_kind: &[Vec<ClauseId>],
    any_kind_clauses: &[ClauseId],
    token_by_kind: &[Vec<ClauseId>],
    any_token_clauses: &[ClauseId],
) -> ProgramProfile {
    let rule_profiles: Box<[PlanProfile]> = plans.iter().map(PlanProfile::from).collect();
    let mut screened_clauses = 0_usize;
    let mut unscreened_clauses = 0_usize;
    let mut token_root_clauses = 0_usize;
    let mut token_needing_clauses = 0_usize;
    let mut cfg_needing_clauses = 0_usize;
    let mut window_clauses = 0_usize;
    let mut unscreened_rules = BTreeSet::new();
    let mut token_root_rules = BTreeSet::new();
    let mut cfg_rules = BTreeSet::new();
    for clause in clauses {
        let screened = !clause.literal_groups.is_empty()
            || !clause.regex_ids.is_empty()
            || !clause.file_guards.is_empty()
            || !clause.file_or_groups.is_empty();
        if screened {
            screened_clauses += 1;
        } else {
            unscreened_clauses += 1;
            let _inserted = unscreened_rules.insert(clause.rule);
        }
        if clause.root.element != MatchElement::Node {
            token_root_clauses += 1;
            let _inserted = token_root_rules.insert(clause.rule);
        }
        if clause.needs_tokens == Flag::Raised {
            token_needing_clauses += 1;
        }
        if clause.needs_cfg == Flag::Raised {
            cfg_needing_clauses += 1;
            let _inserted = cfg_rules.insert(clause.rule);
        }
        if clause.has_window == Flag::Raised {
            window_clauses += 1;
        }
    }
    let mut keyed_sibling_edges = 0_usize;
    let mut unkeyed_sibling_edges = 0_usize;
    let mut descendant_edges = 0_usize;
    let mut ancestor_edges = 0_usize;
    let mut unkeyed_sibling_rules = Vec::new();
    let mut descendant_rules = Vec::new();
    for (rule_idx, rp) in rule_profiles.iter().enumerate() {
        keyed_sibling_edges += usize::from(rp.keyed_sibling_edges);
        unkeyed_sibling_edges += usize::from(rp.unkeyed_sibling_edges);
        descendant_edges += usize::from(rp.descendant_edges);
        ancestor_edges += usize::from(rp.ancestor_edges);
        if usize::from(rp.unkeyed_sibling_edges) > 0 {
            unkeyed_sibling_rules.push(rule_idx);
        }
        if usize::from(rp.descendant_edges) > 0 {
            descendant_rules.push(rule_idx);
        }
    }
    let node_max = by_kind
        .iter()
        .map(|bucket| bucket.len() + any_kind_clauses.len())
        .max()
        .unwrap_or(any_kind_clauses.len());
    let token_max = token_by_kind
        .iter()
        .map(|bucket| bucket.len() + any_token_clauses.len())
        .max()
        .unwrap_or(any_token_clauses.len());
    let max_anchor_fanout = node_max.max(token_max);
    ProgramProfile {
        rules: plans.len().into(),
        clauses: clauses.len().into(),
        screened_clauses: screened_clauses.into(),
        unscreened_clauses: unscreened_clauses.into(),
        token_root_clauses: token_root_clauses.into(),
        token_needing_clauses: token_needing_clauses.into(),
        cfg_needing_clauses: cfg_needing_clauses.into(),
        window_clauses: window_clauses.into(),
        keyed_sibling_edges: keyed_sibling_edges.into(),
        unkeyed_sibling_edges: unkeyed_sibling_edges.into(),
        descendant_edges: descendant_edges.into(),
        ancestor_edges: ancestor_edges.into(),
        max_anchor_fanout: max_anchor_fanout.into(),
        unscreened_rules: unscreened_rules.into_iter().collect(),
        token_root_rules: token_root_rules.into_iter().collect(),
        unkeyed_sibling_rules: unkeyed_sibling_rules.into_boxed_slice(),
        descendant_rules: descendant_rules.into_boxed_slice(),
        cfg_rules: cfg_rules.into_iter().collect(),
        rule_profiles,
    }
}

/// Build the pack-wide literal automaton, regex pre-screen, and shared comment directive grammar.
fn build_screens(
    state: PackState,
) -> Result<(LiteralScreen, RegexScreen, CommentDirectiveGrammar), DirectCompileError> {
    let literal_screen = if state.needles.is_empty() {
        LiteralScreen::Disabled
    } else {
        let ac = AhoCorasick::builder()
            .kind(Some(AhoCorasickKind::DFA))
            .build(&state.needles)
            .map_err(|_error| DirectCompileError::LiteralAutomaton)?;
        LiteralScreen::Automaton {
            ac: Box::new(ac),
            pattern_count: state.needles.len(),
        }
    };
    let regex_screen = if state.regexes.is_empty() {
        RegexScreen::Disabled
    } else {
        RegexScreen::Patterns(state.regexes.into_boxed_slice())
    };
    let comment_grammar = match state.comment_spec {
        None => CommentDirectiveGrammar::Unused,
        Some((directive, entry)) => CommentDirectiveGrammar::Active {
            directive: Regex::new(&directive).map_err(|_error| DirectCompileError::InvalidRegex)?,
            entry: Regex::new(&entry).map_err(|_error| DirectCompileError::InvalidRegex)?,
        },
    };
    Ok((literal_screen, regex_screen, comment_grammar))
}

/// Precompute pack-wide descent actions and per-clause descent masks.
fn build_descent_tables(
    grammar: &[GrammarClosure],
    max_kind: usize,
    active_root_kinds: &[Flag],
    any_kind_clauses: &[ClauseId],
    has_token_roots: Flag,
    clauses: &mut [CompiledClause],
) -> Vec<WalkAction> {
    let mut grammar_children = Vec::with_capacity(max_kind);
    let mut descend = Vec::with_capacity(max_kind);
    for slot in 0..max_kind {
        let entry = grammar.iter().find(|item| usize::from(item.root) == slot);
        let children: Box<[KindBits]> = entry
            .map(|item| {
                item.descendants
                    .iter()
                    .map(|&kind| KindBits(kind))
                    .collect()
            })
            .unwrap_or_default();
        let can_reach_active = children.iter().any(|kind| {
            active_root_kinds.get(usize::from(u16::from(*kind))) == Some(&Flag::Raised)
        });
        let action = if !any_kind_clauses.is_empty()
            || has_token_roots == Flag::Raised
            || grammar.is_empty()
            || entry.is_none()
            || can_reach_active
        {
            WalkAction::Descend
        } else {
            WalkAction::SkipSubtree
        };
        grammar_children.push(children);
        descend.push(action);
    }

    for clause in clauses {
        let mut mask = vec![Flag::Lowered; max_kind];
        let wildcard = clause.root_kinds.is_empty()
            || clause.root.element != MatchElement::Node
            || grammar.is_empty();
        for (slot, flag) in mask.iter_mut().enumerate() {
            let entry_present = grammar.iter().any(|item| usize::from(item.root) == slot);
            let reaches = grammar_children
                .get(slot)
                .is_some_and(|kids| kids.iter().any(|kind| clause.root_kinds.contains(kind)));
            if wildcard || !entry_present || reaches {
                *flag = Flag::Raised;
            }
        }
        clause.descend_mask = mask.into_boxed_slice();
        populate_edge_skip_masks(&mut clause.root, grammar);
    }
    descend
}

/// Populate proven-exclusion `skip_descend_mask` on every `Navigation::Descendant` edge.
///
/// Only kinds explicitly present in `grammar` whose declared descendants cannot reach any
/// target kind are marked skippable; undeclared sparse kinds are never skipped.
fn populate_edge_skip_masks(shape: &mut CompiledShape, grammar: &[GrammarClosure]) {
    for edge in &mut shape.edges {
        if edge.navigation == Navigation::Descendant
            && edge.target.element == MatchElement::Node
            && !edge.target.kinds.is_empty()
            && !grammar.is_empty()
        {
            let mut skip = KindMask::empty();
            for item in grammar {
                let reaches = item
                    .descendants
                    .iter()
                    .any(|&kind| edge.target.kinds.contains(&KindBits(kind)));
                if !reaches && usize::from(item.root) < 1024 {
                    skip.insert(KindBits(item.root));
                }
            }
            edge.skip_descend_mask = skip;
        }
        populate_edge_skip_masks(&mut edge.target, grammar);
    }
}

/// Whether `bytes` is selective enough to justify inclusion in the whole-file Aho-Corasick screen.
fn is_selective_file_needle(bytes: &[u8]) -> Flag {
    if bytes.len() >= 2 || bytes == b"\\" {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `value` reads `MatchProperty::Index` on any bound slot.
fn value_reads_index(value: &MatchValue) -> Flag {
    match value {
        MatchValue::Read(_, MatchProperty::FieldIndex) => Flag::Raised,
        MatchValue::StripPrefix(inner, _) | MatchValue::StripSuffix(inner, _) => {
            value_reads_index(inner)
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => {
            if value_reads_index(left) == Flag::Raised || value_reads_index(right) == Flag::Raised {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..)
        | MatchValue::SameSet(..) => Flag::Lowered,
    }
}

/// Compiled condition partition and clause-level property flags.
struct CompiledConditions {
    /// Path-only conditions evaluated before parsing.
    file_guards: Vec<CompiledCondition>,
    /// Remaining conditions sorted by evaluation stage.
    conditions: Vec<CompiledCondition>,
    /// Whether any condition uses a window aggregate.
    has_window: Flag,
    /// Whether any condition reads a collection-expanding property.
    has_collection: Flag,
    /// Whether any condition reads a CFG property.
    needs_cfg: Flag,
}

/// Compile and partition a clause's conditions into pre-parse file guards and post-match checks.
fn compile_clause_conditions(
    raw_conditions: &[MatchCondition],
    state: &mut PackState,
    literal_groups: &mut Vec<Box<[usize]>>,
) -> Result<CompiledConditions, DirectCompileError> {
    let mut file_guards = Vec::new();
    let mut conditions = Vec::new();
    let mut has_window = Flag::Lowered;
    let mut has_collection = Flag::Lowered;
    let mut needs_cfg = Flag::Lowered;

    for cond in raw_conditions {
        let compiled = compile_condition(cond)?;
        if value_has_window(&cond.left) == Flag::Raised
            || value_has_window(&cond.right) == Flag::Raised
        {
            has_window = Flag::Raised;
        }
        if compiled
            .reads
            .iter()
            .any(|(_, prop)| is_collection_property(*prop) == Flag::Raised)
        {
            has_collection = Flag::Raised;
        }
        if compiled.reads.iter().any(|(_, prop)| {
            matches!(
                prop,
                SyntaxProperty::FlowPath
                    | SyntaxProperty::FlowReachable
                    | SyntaxProperty::FlowImplicitReturn
            )
        }) {
            needs_cfg = Flag::Raised;
        }
        if is_file_only_condition(cond) == Flag::Raised {
            file_guards.push(compiled);
        } else {
            if cond.comparison == Comparison::Equal
                && let (MatchValue::Read(_, MatchProperty::Text), MatchValue::Bytes(word))
                | (MatchValue::Bytes(word), MatchValue::Read(_, MatchProperty::Text)) =
                    (&cond.left, &cond.right)
            {
                let bytes = word.as_ref().as_bytes();
                if is_selective_file_needle(bytes) == Flag::Raised {
                    let id = state.intern_needle(bytes);
                    literal_groups.push(Box::new([id]));
                }
            }
            conditions.push(compiled);
        }
    }
    conditions.sort_by_key(condition_stage);
    Ok(CompiledConditions {
        file_guards,
        conditions,
        has_window,
        has_collection,
        needs_cfg,
    })
}

/// Positive allowlist validating regex conditions target only lexical tokens or bounded string facts.
fn validate_condition_regex(
    root: &StructuralMatch,
    cond: &MatchCondition,
) -> Result<(), DirectCompileError> {
    if !matches!(cond.comparison, Comparison::Matches | Comparison::Excludes) {
        return Ok(());
    }
    let allowed_fact = matches!(
        &cond.left,
        MatchValue::Between(_, _)
            | MatchValue::Read(
                _,
                MatchProperty::File
                    | MatchProperty::Fact(
                        SyntaxProperty::StringDecoded
                            | SyntaxProperty::StaticName
                            | SyntaxProperty::QualifiedName
                            | SyntaxProperty::BindingTarget
                            | SyntaxProperty::PatternFlags
                            | SyntaxProperty::PatternCharacter
                            | SyntaxProperty::DecorationItem
                            | SyntaxProperty::DecorationTarget
                            | SyntaxProperty::NumericDigits
                            | SyntaxProperty::NumericSuffix,
                    ),
            )
    );
    let allowed_token = matches!(
        &cond.left,
        MatchValue::Read(slot, MatchProperty::Text)
            if binding_element(root, *slot) == std::ops::ControlFlow::Break(MatchElement::Token)
    );
    if allowed_fact || allowed_token {
        Ok(())
    } else {
        Err(DirectCompileError::InvalidRegex)
    }
}

/// Find the `MatchElement` of a bound capture slot inside `shape`.
fn binding_element(shape: &StructuralMatch, slot: Count) -> std::ops::ControlFlow<MatchElement> {
    let mode = if slot == Count(0) {
        CaptureMode::Project
    } else {
        CaptureMode::Operand(slot)
    };
    if shape.capture == mode {
        return std::ops::ControlFlow::Break(shape.element);
    }
    shape
        .edges
        .iter()
        .try_for_each(|edge| binding_element(&edge.target, slot))
}

/// Compile and partition scalar `where (... or ...)` groups into pre-parse file groups and row groups.
fn compile_or_groups(
    root: &StructuralMatch,
    groups: &[ryo_plan::pattern_plan::types::OrBranches],
    needs_cfg: &mut Flag,
) -> Result<(Vec<CompiledOrGroup>, Vec<CompiledOrGroup>), DirectCompileError> {
    let mut file_groups = Vec::new();
    let mut row_groups = Vec::new();
    for group in groups {
        let mut branches = Vec::with_capacity(group.0.len());
        for branch in &group.0 {
            let mut compiled_branch = Vec::with_capacity(branch.len());
            for cond in branch {
                validate_condition_regex(root, cond)?;
                if value_has_window(&cond.left) == Flag::Raised
                    || value_has_window(&cond.right) == Flag::Raised
                    || matches!(cond.right, MatchValue::Path(_))
                {
                    return Err(DirectCompileError::InvalidRegex);
                }
                let compiled = compile_condition(cond)?;
                if compiled.reads.iter().any(|(_, prop)| {
                    *prop == SyntaxProperty::FlowPath
                        || is_collection_property(*prop) == Flag::Raised
                        || matches!(
                            prop,
                            SyntaxProperty::DecorationTarget | SyntaxProperty::DecorationArguments
                        )
                }) {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if compiled.reads.iter().any(|(_, prop)| {
                    matches!(
                        prop,
                        SyntaxProperty::FlowReachable | SyntaxProperty::FlowImplicitReturn
                    )
                }) {
                    *needs_cfg = Flag::Raised;
                }
                compiled_branch.push(compiled);
            }
            branches.push(compiled_branch.into_boxed_slice());
        }
        let is_file_only = branches.iter().all(|branch| {
            branch
                .iter()
                .all(|cond| is_file_only_condition(&cond.condition) == Flag::Raised)
        });
        let compiled = CompiledOrGroup(branches.into_boxed_slice());
        if is_file_only {
            file_groups.push(compiled);
        } else {
            row_groups.push(compiled);
        }
    }
    Ok((file_groups, row_groups))
}

/// Validate that slot 0 is exclusively `CaptureMode::Project` and every capture slot has a unique producer.
fn validate_capture_slots(
    shape: &StructuralMatch,
    seen: &mut BTreeSet<Count>,
) -> Result<(), DirectCompileError> {
    match shape.capture {
        CaptureMode::Project => {
            if !seen.insert(Count(0)) {
                return Err(DirectCompileError::InvalidCapture);
            }
        }
        CaptureMode::Operand(slot) => {
            if slot == Count(0) || !seen.insert(slot) {
                return Err(DirectCompileError::InvalidCapture);
            }
        }
        CaptureMode::Local => {}
    }
    for edge in &shape.edges {
        validate_capture_slots(&edge.target, seen)?;
    }
    Ok(())
}

/// Compile one `MatchClause` into a `CompiledClause`.
fn compile_clause(
    rule: usize,
    clause: &MatchClause,
    state: &mut PackState,
    max_kind: &mut usize,
) -> Result<CompiledClause, DirectCompileError> {
    let mut seen_captures = BTreeSet::new();
    validate_capture_slots(&clause.root, &mut seen_captures)?;
    let all_or_conds = clause
        .or_groups
        .iter()
        .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter()));
    let uses_index = if clause.conditions.iter().chain(all_or_conds).any(|cond| {
        value_reads_index(&cond.left) == Flag::Raised
            || value_reads_index(&cond.right) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let has_window_pre = if clause.conditions.iter().any(|cond| {
        value_has_window(&cond.left) == Flag::Raised
            || value_has_window(&cond.right) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let mut needs_tokens = Flag::Lowered;
    let mut literal_groups = Vec::new();
    let mut regex_ids = Vec::new();
    let is_token_root = if clause.root.element == MatchElement::Node {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let mut shape_ctx = ShapeCompileCtx {
        pack: state,
        max_kind,
        needs_tokens: &mut needs_tokens,
        literal_groups: &mut literal_groups,
        regex_ids: &mut regex_ids,
        uses_index,
        has_window: has_window_pre,
    };
    for cond in &clause.conditions {
        validate_condition_regex(&clause.root, cond)?;
    }
    let root = compile_shape(&clause.root, &mut shape_ctx, Flag::Raised, is_token_root)?;
    validate_edge_key_provenance(&root, &BTreeSet::new())?;
    let CompiledConditions {
        file_guards,
        conditions,
        has_window,
        has_collection,
        mut needs_cfg,
    } = compile_clause_conditions(&clause.conditions, state, &mut literal_groups)?;
    let (file_or_groups, or_groups) =
        compile_or_groups(&clause.root, &clause.or_groups, &mut needs_cfg)?;

    let policy = compile_policy(&clause.suppression, state)?;
    let equi_joins = extract_equi_joins(&conditions);
    let max_root_end = extract_max_root_end(&root, &conditions);
    let root_kinds = root.kinds.clone();
    let (required_child_masks, root_required_needle, root_needs_children, root_needs_tokens) =
        derive_root_guards(&root);
    Ok(CompiledClause {
        rule,
        root,
        extent: clause.extent,
        file_guards: file_guards.into_boxed_slice(),
        file_or_groups: file_or_groups.into_boxed_slice(),
        conditions: conditions.into_boxed_slice(),
        or_groups: or_groups.into_boxed_slice(),
        equi_joins,
        policy,
        literal_groups: literal_groups.into_boxed_slice(),
        regex_ids: regex_ids.into_boxed_slice(),
        needs_tokens,
        needs_cfg,
        has_window,
        has_collection,
        root_kinds,
        required_child_masks,
        root_required_needle,
        max_root_end,
        root_needs_children,
        root_needs_tokens,
        descend_mask: Box::new([]),
    })
}

/// Extract an inclusive upper bound on the root node's end offset (`root.end <= limit`) when sound.
fn extract_max_root_end(root: &CompiledShape, conditions: &[CompiledCondition]) -> MaxByteOffset {
    if !matches!(root.capture_pattern, CapturePattern::Whole) {
        return MaxByteOffset::Unbounded;
    }
    let root_slot = match root.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(slot) => slot,
        CaptureMode::Local => return MaxByteOffset::Unbounded,
    };
    let mut bound = MaxByteOffset::Unbounded;
    for compiled in conditions {
        let candidate = match (
            &compiled.condition.left,
            compiled.condition.comparison,
            &compiled.condition.right,
        ) {
            (
                MatchValue::Read(slot, MatchProperty::End),
                Comparison::AtMost | Comparison::Equal,
                MatchValue::Number(limit),
            ) if *slot == root_slot => u32::try_from(i64::from(*limit)).ok(),
            (
                MatchValue::Read(slot, MatchProperty::End),
                Comparison::Less,
                MatchValue::Number(limit),
            ) if *slot == root_slot => i64::from(*limit)
                .checked_sub(1)
                .and_then(|val| u32::try_from(val).ok()),
            (
                MatchValue::Number(limit),
                Comparison::AtLeast | Comparison::Equal,
                MatchValue::Read(slot, MatchProperty::End),
            ) if *slot == root_slot => u32::try_from(i64::from(*limit)).ok(),
            (
                MatchValue::Number(limit),
                Comparison::Greater,
                MatchValue::Read(slot, MatchProperty::End),
            ) if *slot == root_slot => i64::from(*limit)
                .checked_sub(1)
                .and_then(|val| u32::try_from(val).ok()),
            _ => None,
        };
        if let Some(limit) = candidate {
            bound = match bound {
                MaxByteOffset::Unbounded => MaxByteOffset::AtMost(Offset(limit)),
                MaxByteOffset::AtMost(prev) => MaxByteOffset::AtMost(Offset(prev.0.min(limit))),
            };
        }
    }
    bound
}

/// Extract slot-to-slot equality joins (`left.prop == right.prop`) ordered cheapest-first.
fn extract_equi_joins(conditions: &[CompiledCondition]) -> Box<[EquiJoin]> {
    let mut collection_slots = BTreeSet::new();
    for compiled in conditions {
        for &(slot, prop) in &compiled.reads {
            if is_collection_property(prop) == Flag::Raised {
                let _inserted = collection_slots.insert(slot);
            }
        }
    }
    let mut joins = Vec::new();
    for compiled in conditions {
        if compiled.condition.comparison != Comparison::Equal {
            continue;
        }
        if let (MatchValue::Read(left, left_prop), MatchValue::Read(right, right_prop)) =
            (&compiled.condition.left, &compiled.condition.right)
            && left != right
            && left_prop == right_prop
            && let Some(property) = equi_join_property(*left_prop)
        {
            let span_mutated = matches!(
                property,
                EquiJoinProperty::Start | EquiJoinProperty::End | EquiJoinProperty::Text
            ) && (collection_slots.contains(left)
                || collection_slots.contains(right));
            if !span_mutated {
                joins.push(EquiJoin {
                    left: *left,
                    right: *right,
                    property,
                });
            }
        }
    }
    joins.sort_by_key(|join| equi_join_cost(join.property));
    joins.into_boxed_slice()
}

/// Map a `MatchProperty` to its canonical `EquiJoinProperty` if eligible for factored hash-joining.
const fn equi_join_property(property: MatchProperty) -> Option<EquiJoinProperty> {
    match property {
        MatchProperty::FieldIndex => Some(EquiJoinProperty::FieldIndex),
        MatchProperty::Start => Some(EquiJoinProperty::Start),
        MatchProperty::End => Some(EquiJoinProperty::End),
        MatchProperty::Text => Some(EquiJoinProperty::Text),
        MatchProperty::Fact(prop)
            if matches!(
                prop,
                SyntaxProperty::ExpressionKey
                    | SyntaxProperty::BindingId
                    | SyntaxProperty::ScopeId
                    | SyntaxProperty::StaticName
                    | SyntaxProperty::QualifiedName
                    | SyntaxProperty::StringDecoded
            ) =>
        {
            Some(EquiJoinProperty::Fact(prop))
        }
        MatchProperty::File
        | MatchProperty::Op
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column
        | MatchProperty::Fact(_) => None,
    }
}

/// Prefer zero-fact joins before local non-semantic facts, and semantic facts last.
const fn equi_join_cost(property: EquiJoinProperty) -> u8 {
    match property {
        EquiJoinProperty::FieldIndex | EquiJoinProperty::Start | EquiJoinProperty::End => 0,
        EquiJoinProperty::Text => 1,
        EquiJoinProperty::Fact(
            SyntaxProperty::ExpressionKey
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::StringDecoded,
        ) => 2,
        EquiJoinProperty::Fact(_) => 3,
    }
}

/// Compile one clause suppression policy and verify pack-wide comment directive consistency.
fn compile_policy(
    suppression: &EmissionPolicy,
    state: &mut PackState,
) -> Result<CompiledPolicy, DirectCompileError> {
    match suppression {
        EmissionPolicy::Unconditional => Ok(CompiledPolicy::Unconditional),
        EmissionPolicy::Suppress(request) => Ok(CompiledPolicy::Suppress(request.clone())),
        EmissionPolicy::Comments {
            rule: rule_name,
            directive,
            entry,
        } => {
            let spec = (directive.as_ref().to_owned(), entry.as_ref().to_owned());
            if let Some(existing) = &state.comment_spec {
                if existing != &spec {
                    return Err(DirectCompileError::ConflictingCommentGrammar);
                }
            } else {
                state.comment_spec = Some(spec);
            }
            Ok(CompiledPolicy::Comments(rule_name.as_ref().into()))
        }
    }
}

/// Recursively lift guaranteed required needles from positive downward edges inside `shape`.
fn collect_positive_downward_needle(shape: &CompiledShape, out: &mut RequiredNeedle) {
    update_required_needle(out, shape.required_needle.clone());
    for edge in &shape.edges {
        let positive = matches!(
            edge.seal,
            Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
        ) || matches!(edge.seal, Seal::Count(expected) if expected.0 > 0);
        if !positive {
            continue;
        }
        if matches!(
            edge.navigation,
            Navigation::Child | Navigation::Field(_) | Navigation::Descendant
        ) {
            collect_positive_downward_needle(&edge.target, out);
        }
    }
}

/// Extract O(1) root pre-guards (required direct child masks, byte needle, and child/token demand).
fn derive_root_guards(root: &CompiledShape) -> (Box<[KindMask]>, RequiredNeedle, Flag, Flag) {
    let mut required_child_masks = Vec::new();
    let mut root_required_needle = RequiredNeedle::None;
    collect_positive_downward_needle(root, &mut root_required_needle);
    let mut root_needs_children = Flag::Lowered;
    let mut root_needs_tokens = Flag::Lowered;

    for edge in &root.edges {
        if matches!(edge.navigation, Navigation::Child | Navigation::Field(_)) {
            if edge.target.element != MatchElement::Token {
                root_needs_children = Flag::Raised;
            }
            if edge.target.element != MatchElement::Node {
                root_needs_tokens = Flag::Raised;
            }
        }
        let positive = matches!(
            edge.seal,
            Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
        ) || matches!(edge.seal, Seal::Count(expected) if expected.0 > 0);
        if !positive {
            continue;
        }
        if matches!(edge.navigation, Navigation::Child | Navigation::Field(_))
            && matches!(edge.through, EdgePath::Direct)
            && edge.target.element == MatchElement::Node
            && let TokenSelection::Only(mask) = edge.target.kind_mask
        {
            required_child_masks.push(mask);
        }
    }
    (
        required_child_masks.into_boxed_slice(),
        root_required_needle,
        root_needs_children,
        root_needs_tokens,
    )
}

/// Result of deriving a sound unanchored file-level regex from a parsed `Hir`.
enum FileRegex {
    /// Regex contains word-boundary lookarounds or can match empty bytes; cannot screen soundly.
    Unsuitable,
    /// Sound file-level necessary regex paired with its canonical string key and byte guard.
    Ready {
        /// Canonical string key for deduplication.
        canonical: String,
        /// Compiled unanchored byte regex paired with optional fast byte-presence guard.
        screened: ScreenedRegex,
    },
}

/// Strip start/end anchors from `hir`; fail with `Err(())` if any word-boundary lookaround appears.
fn strip_edge_anchors(hir: Hir) -> Result<Hir, ()> {
    match hir.into_kind() {
        HirKind::Empty => Ok(Hir::empty()),
        HirKind::Literal(lit) => Ok(Hir::literal(lit.0)),
        HirKind::Class(cls) => Ok(Hir::class(cls)),
        HirKind::Look(look) => match look {
            Look::Start
            | Look::End
            | Look::StartLF
            | Look::EndLF
            | Look::StartCRLF
            | Look::EndCRLF => Ok(Hir::empty()),
            Look::WordAscii
            | Look::WordAsciiNegate
            | Look::WordUnicode
            | Look::WordUnicodeNegate
            | Look::WordStartAscii
            | Look::WordEndAscii
            | Look::WordStartUnicode
            | Look::WordEndUnicode
            | Look::WordStartHalfAscii
            | Look::WordEndHalfAscii
            | Look::WordStartHalfUnicode
            | Look::WordEndHalfUnicode => Err(()),
        },
        HirKind::Repetition(rep) => Ok(Hir::repetition(Repetition {
            min: rep.min,
            max: rep.max,
            greedy: rep.greedy,
            sub: Box::new(strip_edge_anchors(*rep.sub)?),
        })),
        HirKind::Capture(cap) => Ok(Hir::capture(Capture {
            index: cap.index,
            name: cap.name,
            sub: Box::new(strip_edge_anchors(*cap.sub)?),
        })),
        HirKind::Concat(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(strip_edge_anchors(item)?);
            }
            Ok(Hir::concat(out))
        }
        HirKind::Alternation(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(strip_edge_anchors(item)?);
            }
            Ok(Hir::alternation(out))
        }
    }
}

/// Derive a sound file-level unanchored regex from `hir` using `regex-syntax` AST semantics.
fn file_level_regex(hir: &Hir) -> Result<FileRegex, DirectCompileError> {
    let Ok(stripped) = strip_edge_anchors(hir.clone()) else {
        return Ok(FileRegex::Unsuitable);
    };
    let canonical = stripped.to_string();
    if canonical.is_empty() {
        return Ok(FileRegex::Unsuitable);
    }
    let compiled = Regex::new(&canonical).map_err(|_error| DirectCompileError::InvalidRegex)?;
    if compiled.is_match(b"") {
        return Ok(FileRegex::Unsuitable);
    }
    let byte_guard = derive_byte_guard(&stripped);
    Ok(FileRegex::Ready {
        canonical,
        screened: ScreenedRegex {
            byte_guard,
            regex: compiled,
        },
    })
}

/// Whether `mask` excludes all common ASCII text bytes (`\t`, `\n`, `\r`, `0x20..=0x7e`).
fn is_selective_byte_mask(mask: &ByteBitMask) -> Flag {
    for byte in *b"\t\n\r" {
        if mask.contains(byte) == Flag::Raised {
            return Flag::Lowered;
        }
    }
    for byte in 0x20_u8..=0x7e_u8 {
        if mask.contains(byte) == Flag::Raised {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Derive a sound 256-bit byte-presence guard from a character-class HIR when selective.
fn derive_byte_guard(hir: &Hir) -> ScreenByteGuard {
    match hir.kind() {
        HirKind::Capture(cap) => derive_byte_guard(&cap.sub),
        HirKind::Repetition(rep) if rep.min >= 1 => derive_byte_guard(&rep.sub),
        HirKind::Concat(parts) => {
            for part in parts {
                let guard = derive_byte_guard(part);
                if matches!(guard, ScreenByteGuard::AnyByte(_)) {
                    return guard;
                }
            }
            ScreenByteGuard::None
        }
        HirKind::Class(Class::Bytes(cls)) => {
            let mut mask = ByteBitMask::empty();
            for range in cls.ranges() {
                for byte in range.start()..=range.end() {
                    mask.insert(byte);
                }
            }
            if is_selective_byte_mask(&mask) == Flag::Raised {
                ScreenByteGuard::AnyByte(mask)
            } else {
                ScreenByteGuard::None
            }
        }
        HirKind::Class(Class::Unicode(cls)) => {
            let mut mask = ByteBitMask::empty();
            let mut has_non_ascii = Flag::Lowered;
            for range in cls.ranges() {
                let lo = u32::from(range.start());
                let hi = u32::from(range.end());
                if lo <= 0x7f {
                    let ascii_hi = hi.min(0x7f);
                    for cp in lo..=ascii_hi {
                        if let Ok(byte) = u8::try_from(cp) {
                            mask.insert(byte);
                        }
                    }
                }
                if hi >= 0x80 {
                    has_non_ascii = Flag::Raised;
                }
            }
            if has_non_ascii == Flag::Raised {
                mask.insert_non_ascii();
            }
            if is_selective_byte_mask(&mask) == Flag::Raised {
                ScreenByteGuard::AnyByte(mask)
            } else {
                ScreenByteGuard::None
            }
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Alternation(_) => ScreenByteGuard::None,
    }
}

/// Collect mandatory sub-HIR expressions that must appear in every match of `hir`.
fn collect_mandatory_hirs<'a>(hir: &'a Hir, out: &mut Vec<&'a Hir>) {
    out.push(hir);
    match hir.kind() {
        HirKind::Capture(cap) => collect_mandatory_hirs(&cap.sub, out),
        HirKind::Repetition(rep) if rep.min >= 1 => collect_mandatory_hirs(&rep.sub, out),
        HirKind::Concat(parts) => {
            for part in parts {
                collect_mandatory_hirs(part, out);
            }
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Class(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Alternation(_) => {}
    }
}

/// Extract a guaranteed non-empty literal substring or small alternation set from `hir`.
fn extract_required_needle(hir: &Hir) -> RequiredNeedle {
    let mut best = RequiredNeedle::None;
    let mut mandatory = Vec::new();
    collect_mandatory_hirs(hir, &mut mandatory);

    for sub in mandatory {
        let seq = Extractor::new().extract(sub);
        let Some(literals) = seq.literals() else {
            continue;
        };
        if literals.is_empty() {
            continue;
        }
        if literals.len() == 1
            && let Some(lit) = literals.first()
            && !lit.as_bytes().is_empty()
        {
            update_required_needle(&mut best, RequiredNeedle::Exact(lit.as_bytes().into()));
            continue;
        }
        if let Some(prefix) = seq.longest_common_prefix()
            && !prefix.is_empty()
        {
            update_required_needle(&mut best, RequiredNeedle::Exact(prefix.into()));
            continue;
        }
        if let Some(suffix) = seq.longest_common_suffix()
            && !suffix.is_empty()
        {
            update_required_needle(&mut best, RequiredNeedle::Exact(suffix.into()));
            continue;
        }
        if literals.len() <= 6 && literals.iter().all(|lit| !lit.as_bytes().is_empty()) {
            let group: Box<[Box<[u8]>]> =
                literals.iter().map(|lit| lit.as_bytes().into()).collect();
            update_required_needle(&mut best, RequiredNeedle::AnyOf(group));
        }
    }
    best
}

/// Rank two required needles: prefer `Exact` over `AnyOf`, longer needles, and fewer alternatives.
fn needle_rank(needle: &RequiredNeedle) -> (u8, usize, usize) {
    match needle {
        RequiredNeedle::None => (0, 0, 0),
        RequiredNeedle::AnyOf(group) => {
            let min_len = group.iter().map(|item| item.len()).min().unwrap_or(0);
            (1, min_len, usize::MAX.saturating_sub(group.len()))
        }
        RequiredNeedle::Exact(bytes) => (2, bytes.len(), usize::MAX),
    }
}

/// Prefer the more selective required needle so cheap byte checks reject more non-matches.
fn update_required_needle(current: &mut RequiredNeedle, candidate: RequiredNeedle) {
    if needle_rank(&candidate) > needle_rank(current) {
        *current = candidate;
    }
}

/// Compiled shape test predicates extracted from `StructuralTest`s.
struct CompiledShapeTests {
    /// Allowed operator/modifier tags.
    tags: Vec<KindBits>,
    /// Required exact operator spellings (`tree.operator(node)`).
    op_spellings: OpSpellingFilter,
    /// Forbidden exact operator spellings.
    exclude_op_spellings: Vec<Box<[u8]>>,
    /// Optional exact source bytes filter.
    source_exact: SourceExact,
    /// Required exact byte-set matches.
    source_one_of: Vec<Box<[Box<[u8]>]>>,
    /// Forbidden exact byte-set matches.
    exclude_source_one_of: Vec<Box<[u8]>>,
    /// Optional guaranteed byte substring required inside any match of this shape.
    required_needle: RequiredNeedle,
    /// Optional exact one-based start line filter.
    line_exact: LineExact,
    /// Whether only indentation may precede this element on its line.
    line_head: Flag,
    /// Required byte-slice regexes.
    matches: Vec<Regex>,
    /// Forbidden byte-slice regexes.
    excludes: Vec<Regex>,
    /// Whole-node or group-1 byte projection.
    capture_pattern: CapturePattern,
}

/// Intern finite non-empty required literal groups from `hir` without redundant sub-literals.
fn intern_hir_literals(hir: &Hir, state: &mut PackState, literal_groups: &mut Vec<Box<[usize]>>) {
    let seq = Extractor::new().extract(hir);
    if let Some(literals) = seq.literals()
        && !literals.is_empty()
        && literals.len() <= 8
        && literals
            .iter()
            .all(|lit| is_selective_file_needle(lit.as_bytes()) == Flag::Raised)
    {
        let mut group = Vec::with_capacity(literals.len());
        for lit in literals {
            group.push(state.intern_needle(lit.as_bytes()));
        }
        if !literal_groups
            .iter()
            .any(|existing| existing.as_ref() == group.as_slice())
        {
            literal_groups.push(group.into_boxed_slice());
        }
        return;
    }
    match hir.kind() {
        HirKind::Capture(cap) => intern_hir_literals(&cap.sub, state, literal_groups),
        HirKind::Repetition(rep) if rep.min >= 1 => {
            intern_hir_literals(&rep.sub, state, literal_groups);
        }
        HirKind::Concat(parts) => {
            for part in parts {
                intern_hir_literals(part, state, literal_groups);
            }
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Class(_)
        | HirKind::Look(_)
        | HirKind::Repetition(_)
        | HirKind::Alternation(_) => {}
    }
}

/// Parse, extract screening literals, and compile one positive regex pattern.
fn compile_positive_regex(
    pattern: &str,
    required_needle: &mut RequiredNeedle,
    state: &mut PackState,
    literal_groups: &mut Vec<Box<[usize]>>,
    regex_ids: &mut Vec<usize>,
    positive_branch: Flag,
    screen_regex: Flag,
) -> Result<Regex, DirectCompileError> {
    let hir = regex_syntax::ParserBuilder::new()
        .utf8(false)
        .build()
        .parse(pattern)
        .map_err(|_error| DirectCompileError::InvalidRegex)?;
    update_required_needle(required_needle, extract_required_needle(&hir));
    if positive_branch == Flag::Raised {
        intern_hir_literals(&hir, state, literal_groups);
        if screen_regex == Flag::Raised
            && let FileRegex::Ready {
                canonical,
                screened,
            } = file_level_regex(&hir)?
        {
            regex_ids.push(state.intern_regex(canonical, screened));
        }
    }
    Regex::new(pattern).map_err(|_error| DirectCompileError::InvalidRegex)
}

/// Lower exact operator and source-set predicates onto `out`.
fn compile_exact_set_test(
    test: &StructuralTest,
    out: &mut CompiledShapeTests,
    state: &mut PackState,
    literal_groups: &mut Vec<Box<[usize]>>,
    positive_branch: Flag,
) {
    match test {
        StructuralTest::OpSpelling(words) => {
            let bytes: Vec<Box<[u8]>> = words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect();
            if positive_branch == Flag::Raised
                && !bytes.is_empty()
                && bytes.len() <= 8
                && bytes
                    .iter()
                    .all(|item| is_selective_file_needle(item) == Flag::Raised)
            {
                literal_groups.push(bytes.iter().map(|item| state.intern_needle(item)).collect());
            }
            out.op_spellings = match std::mem::replace(&mut out.op_spellings, OpSpellingFilter::Any)
            {
                OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
                OpSpellingFilter::Any if bytes.is_empty() => OpSpellingFilter::Impossible,
                OpSpellingFilter::Any => OpSpellingFilter::OneOf(bytes.into_boxed_slice()),
                OpSpellingFilter::OneOf(existing) => {
                    let intersected: Vec<Box<[u8]>> = existing
                        .into_vec()
                        .into_iter()
                        .filter(|item| bytes.contains(item))
                        .collect();
                    if intersected.is_empty() {
                        OpSpellingFilter::Impossible
                    } else {
                        OpSpellingFilter::OneOf(intersected.into_boxed_slice())
                    }
                }
            };
        }
        StructuralTest::ExcludeOpSpelling(words) => {
            for word in words {
                out.exclude_op_spellings
                    .push(word.as_ref().as_bytes().into());
            }
        }
        StructuralTest::SourceOneOf(words) => {
            let set: crate::direct_match::schema::ByteSet = words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect();
            if positive_branch == Flag::Raised
                && !set.is_empty()
                && set.len() <= 8
                && set
                    .iter()
                    .all(|item| is_selective_file_needle(item) == Flag::Raised)
            {
                literal_groups.push(set.iter().map(|item| state.intern_needle(item)).collect());
            }
            out.source_one_of.push(set);
        }
        StructuralTest::ExcludeSourceOneOf(words) => {
            for word in words {
                out.exclude_source_one_of
                    .push(word.as_ref().as_bytes().into());
            }
        }
        StructuralTest::Tag(_)
        | StructuralTest::Source(_)
        | StructuralTest::Line(_)
        | StructuralTest::LineHead
        | StructuralTest::Matches(_)
        | StructuralTest::Excludes(_)
        | StructuralTest::Capture(_) => {}
    }
}

/// Compile all `StructuralTest`s on one shape and intern positive pre-screen needles/regexes.
fn compile_shape_tests(
    element: MatchElement,
    tests: &[StructuralTest],
    state: &mut PackState,
    literal_groups: &mut Vec<Box<[usize]>>,
    regex_ids: &mut Vec<usize>,
    positive_branch: Flag,
    screen_regex: Flag,
) -> Result<CompiledShapeTests, DirectCompileError> {
    let mut out = CompiledShapeTests {
        tags: Vec::new(),
        op_spellings: OpSpellingFilter::Any,
        exclude_op_spellings: Vec::new(),
        source_exact: SourceExact::Any,
        source_one_of: Vec::new(),
        exclude_source_one_of: Vec::new(),
        required_needle: RequiredNeedle::None,
        line_exact: LineExact::Any,
        line_head: Flag::Lowered,
        matches: Vec::new(),
        excludes: Vec::new(),
        capture_pattern: CapturePattern::Whole,
    };
    for test in tests {
        if element != MatchElement::Token
            && matches!(
                test,
                StructuralTest::Matches(_)
                    | StructuralTest::Excludes(_)
                    | StructuralTest::Capture(_)
            )
        {
            return Err(DirectCompileError::InvalidRegex);
        }
        match test {
            StructuralTest::Tag(items) => out.tags.extend_from_slice(items),
            StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::SourceOneOf(_)
            | StructuralTest::ExcludeSourceOneOf(_) => {
                compile_exact_set_test(test, &mut out, state, literal_groups, positive_branch);
            }
            StructuralTest::Source(word) => {
                let bytes = word.as_ref().as_bytes();
                if !bytes.is_empty() {
                    if positive_branch == Flag::Raised
                        && is_selective_file_needle(bytes) == Flag::Raised
                    {
                        literal_groups.push(Box::new([state.intern_needle(bytes)]));
                    }
                    update_required_needle(
                        &mut out.required_needle,
                        RequiredNeedle::Exact(bytes.into()),
                    );
                }
                out.source_exact = SourceExact::Exact(bytes.into());
            }
            StructuralTest::Line(line) => out.line_exact = LineExact::Exact(*line),
            StructuralTest::LineHead => out.line_head = Flag::Raised,
            StructuralTest::Matches(pattern) => {
                out.matches.push(compile_positive_regex(
                    pattern.as_ref(),
                    &mut out.required_needle,
                    state,
                    literal_groups,
                    regex_ids,
                    positive_branch,
                    screen_regex,
                )?);
            }
            StructuralTest::Excludes(pattern) => {
                out.excludes.push(
                    Regex::new(pattern.as_ref())
                        .map_err(|_error| DirectCompileError::InvalidRegex)?,
                );
            }
            StructuralTest::Capture(pattern) => {
                out.capture_pattern = CapturePattern::Group(compile_positive_regex(
                    pattern.as_ref(),
                    &mut out.required_needle,
                    state,
                    literal_groups,
                    regex_ids,
                    positive_branch,
                    screen_regex,
                )?);
            }
        }
    }
    Ok(out)
}

/// Mutable per-clause compilation state threaded through `compile_shape`.
struct ShapeCompileCtx<'a> {
    /// Shared pack-level needle and regex interner.
    pack: &'a mut PackState,
    /// Running maximum kind code encountered across the pack.
    max_kind: &'a mut usize,
    /// Raised if any shape or axis requires lexical tokens.
    needs_tokens: &'a mut Flag,
    /// Required byte literal groups for this clause.
    literal_groups: &'a mut Vec<Box<[usize]>>,
    /// Required file-level regex IDs for this clause.
    regex_ids: &'a mut Vec<usize>,
    /// Whether the owning clause reads `MatchProperty::FieldIndex`.
    uses_index: Flag,
    /// Whether the owning clause uses an order-sensitive window aggregate.
    has_window: Flag,
}

/// Build a `TokenSelection` mask from a shape's kind list.
fn shape_kind_mask(kinds: &[KindBits]) -> TokenSelection {
    if kinds.is_empty() {
        return TokenSelection::All;
    }
    let mut mask = KindMask::empty();
    for &kind in kinds {
        mask.insert(kind);
    }
    TokenSelection::Only(mask)
}

/// Whether any edge directly on a shape navigates a sibling axis.
fn edges_need_siblings(edges: &[CompiledEdge]) -> Flag {
    if edges.iter().any(|edge| {
        matches!(
            edge.navigation,
            Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::After
                | Navigation::Before
                | Navigation::Leading
        )
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Compile one recursive `StructuralMatch` shape.
fn compile_shape(
    shape: &StructuralMatch,
    ctx: &mut ShapeCompileCtx<'_>,
    positive_branch: Flag,
    screen_regex: Flag,
) -> Result<CompiledShape, DirectCompileError> {
    if shape.element != MatchElement::Node {
        *ctx.needs_tokens = Flag::Raised;
    }
    for &kind in &shape.kinds {
        *ctx.max_kind = (*ctx.max_kind).max(usize::from(u16::from(kind)) + 1);
    }

    let CompiledShapeTests {
        tags,
        op_spellings,
        exclude_op_spellings,
        source_exact,
        source_one_of,
        exclude_source_one_of,
        required_needle,
        line_exact,
        line_head,
        matches,
        excludes,
        capture_pattern,
    } = compile_shape_tests(
        shape.element,
        &shape.tests,
        ctx.pack,
        ctx.literal_groups,
        ctx.regex_ids,
        positive_branch,
        screen_regex,
    )?;

    let mut edges = Vec::with_capacity(shape.edges.len());
    for edge in &shape.edges {
        if matches!(
            edge.navigation,
            Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
        ) {
            *ctx.needs_tokens = Flag::Raised;
        }
        let child_positive = if positive_branch == Flag::Raised
            && matches!(
                edge.seal,
                Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
            ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let target = compile_shape(&edge.target, ctx, child_positive, Flag::Lowered)?;
        edges.push(CompiledEdge {
            navigation: edge.navigation,
            through: edge.through.clone(),
            seal: edge.seal,
            key: edge.key,
            skip_descend_mask: KindMask::empty(),
            target,
        });
    }
    order_shape_edges(&mut edges, ctx.has_window)?;

    let kind_mask = shape_kind_mask(&shape.kinds);
    let has_captures = if shape.capture != CaptureMode::Local
        || edges
            .iter()
            .any(|edge| edge.seal != Seal::Absent && edge.target.has_captures == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let needs_siblings = edges_need_siblings(&edges);

    Ok(CompiledShape {
        element: shape.element,
        kinds: shape.kinds.clone().into_boxed_slice(),
        kind_mask,
        tags: tags.into_boxed_slice(),
        op_spellings,
        exclude_op_spellings: exclude_op_spellings.into_boxed_slice(),
        source_exact,
        source_one_of: source_one_of.into_boxed_slice(),
        exclude_source_one_of: exclude_source_one_of.into_boxed_slice(),
        required_needle,
        line_exact,
        line_head,
        matches: matches.into_boxed_slice(),
        excludes: excludes.into_boxed_slice(),
        capture_pattern,
        edges: edges.into_boxed_slice(),
        capture: shape.capture,
        has_captures,
        needs_siblings,
        uses_index: ctx.uses_index,
    })
}

/// Whether `shape` or any nested edge contains a subtree-walking `Navigation::Descendant` edge.
fn shape_has_descendant(shape: &CompiledShape) -> Flag {
    for edge in &shape.edges {
        if edge.navigation == Navigation::Descendant
            || shape_has_descendant(&edge.target) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Whether `edge` produces output capture rows (as opposed to pure filtering).
fn edge_is_capturing(edge: &CompiledEdge) -> Flag {
    if edge.seal != Seal::Absent && edge.target.has_captures == Flag::Raised {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collect all capture slots bound inside `shape` (ignoring `Seal::Absent` subtrees).
fn collect_shape_bound_slots(shape: &CompiledShape, out: &mut BTreeSet<Count>) {
    match shape.capture {
        CaptureMode::Project => {
            let _inserted = out.insert(Count(0));
        }
        CaptureMode::Operand(slot) => {
            let _inserted = out.insert(slot);
        }
        CaptureMode::Local => {}
    }
    for edge in &shape.edges {
        if edge.seal != Seal::Absent {
            collect_shape_bound_slots(&edge.target, out);
        }
    }
}

/// Collect all `EdgeKey::Equal` owner slots referenced inside `edge` (recursively).
fn collect_edge_key_owners(edge: &CompiledEdge, out: &mut BTreeSet<Count>) {
    if let EdgeKey::Equal { owner, .. } = edge.key {
        let _inserted = out.insert(owner);
    }
    for nested in &edge.target.edges {
        collect_edge_key_owners(nested, out);
    }
}

/// Validate that every `EdgeKey::Equal` owner is already bound in an enclosing or earlier sibling
/// scope (never self-dependent, forward-referenced, or missing) and its member is bound inside target.
fn validate_edge_key_provenance(
    shape: &CompiledShape,
    enclosing_slots: &BTreeSet<Count>,
) -> Result<(), DirectCompileError> {
    let mut available = enclosing_slots.clone();
    match shape.capture {
        CaptureMode::Project => {
            let _inserted = available.insert(Count(0));
        }
        CaptureMode::Operand(slot) => {
            let _inserted = available.insert(slot);
        }
        CaptureMode::Local => {}
    }
    for edge in &shape.edges {
        if let EdgeKey::Equal { sibling, owner, .. } = edge.key {
            if !available.contains(&owner) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
            let mut target_slots = BTreeSet::new();
            collect_shape_bound_slots(&edge.target, &mut target_slots);
            if !target_slots.contains(&sibling) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
        validate_edge_key_provenance(&edge.target, &available)?;
        if edge.seal != Seal::Absent {
            collect_shape_bound_slots(&edge.target, &mut available);
        }
    }
    Ok(())
}

/// Topologically order sibling edges so every `EdgeKey::Equal` owner producer runs before its consumer,
/// using cost rank (or original capture order under windows) only as a tie-breaker among ready edges.
/// Fails loudly with `DirectCompileError::CyclicEdgeKey` if a dependency cycle or self-dependency exists.
fn order_shape_edges(
    edges: &mut Vec<CompiledEdge>,
    has_window: Flag,
) -> Result<(), DirectCompileError> {
    type EdgeOrderKey = (u8, (u8, u8, usize), usize);
    let count = edges.len();
    for edge in edges.iter() {
        if let EdgeKey::Equal { owner, .. } = edge.key {
            let mut own_slots = BTreeSet::new();
            collect_shape_bound_slots(&edge.target, &mut own_slots);
            if own_slots.contains(&owner) {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
        }
    }
    if count <= 1 {
        return Ok(());
    }
    let preserve_capture_order = has_window == Flag::Raised
        && edges
            .iter()
            .filter(|edge| edge_is_capturing(edge) == Flag::Raised)
            .count()
            > 1;

    let mut bound: Vec<BTreeSet<Count>> = Vec::with_capacity(count);
    let mut owners: Vec<BTreeSet<Count>> = Vec::with_capacity(count);
    for edge in edges.iter() {
        let mut slots = BTreeSet::new();
        if edge.seal != Seal::Absent {
            collect_shape_bound_slots(&edge.target, &mut slots);
        }
        let mut needed = BTreeSet::new();
        collect_edge_key_owners(edge, &mut needed);
        for internal in &slots {
            let _removed = needed.remove(internal);
        }
        if let EdgeKey::Equal { owner, .. } = edge.key {
            let _inserted = needed.insert(owner);
        }
        bound.push(slots);
        owners.push(needed);
    }

    let mut placed = vec![Flag::Lowered; count];
    let mut order = Vec::with_capacity(count);
    for _ in 0..count {
        let mut best: Option<(usize, EdgeOrderKey)> = None;
        for (idx, (edge, needed)) in edges.iter().zip(&owners).enumerate() {
            if placed.get(idx) == Some(&Flag::Raised) {
                continue;
            }
            let ready = bound.iter().enumerate().all(|(pred, pred_slots)| {
                pred == idx
                    || placed.get(pred) == Some(&Flag::Raised)
                    || needed.is_disjoint(pred_slots)
            });
            if !ready {
                continue;
            }
            let is_cap = u8::from(edge_is_capturing(edge) == Flag::Raised);
            let rank = if preserve_capture_order && is_cap == 1 {
                (u8::MAX, u8::MAX, idx)
            } else {
                edge_cost_rank(edge)
            };
            let key = (if preserve_capture_order { is_cap } else { 0 }, rank, idx);
            if best.is_none_or(|(_, best_key)| key < best_key) {
                best = Some((idx, key));
            }
        }
        let (chosen, _) = best.ok_or(DirectCompileError::CyclicEdgeKey)?;
        if let Some(slot) = placed.get_mut(chosen) {
            *slot = Flag::Raised;
        }
        order.push(chosen);
    }

    let mut slots: Vec<Option<CompiledEdge>> = edges.drain(..).map(Some).collect();
    for idx in order {
        if let Some(edge) = slots.get_mut(idx).and_then(Option::take) {
            edges.push(edge);
        }
    }
    Ok(())
}

/// Whether a required needle is selective enough to justify querying tokens ahead of node children.
fn is_selective_token_needle(needle: &RequiredNeedle) -> Flag {
    match needle {
        RequiredNeedle::None => Flag::Lowered,
        RequiredNeedle::Exact(bytes) => {
            if bytes.len() >= 2 {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        RequiredNeedle::AnyOf(group) => {
            if group.iter().any(|item| !item.is_empty()) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Order structural edges so cheapest, most selective local checks reject before token/subtree scans.
fn edge_cost_rank(edge: &CompiledEdge) -> (u8, u8, usize) {
    let is_direct_node =
        edge.target.element == MatchElement::Node && matches!(edge.through, EdgePath::Direct);
    let has_needle = !matches!(edge.target.required_needle, RequiredNeedle::None);
    let has_selective_tok_needle =
        is_selective_token_needle(&edge.target.required_needle) == Flag::Raised;
    let has_desc = shape_has_descendant(&edge.target) == Flag::Raised;
    let axis_rank = match edge.navigation {
        Navigation::Parent | Navigation::Ancestor | Navigation::Nearest
            if edge.target.edges.is_empty() =>
        {
            0
        }
        Navigation::Field(_) | Navigation::Child if is_direct_node && has_needle && !has_desc => 1,
        Navigation::Field(_) | Navigation::Child
            if is_direct_node && !edge.target.kinds.is_empty() && !has_desc =>
        {
            2
        }
        Navigation::Field(_) | Navigation::Child
            if edge.target.element == MatchElement::Token && has_selective_tok_needle =>
        {
            3
        }
        Navigation::Field(_) | Navigation::Child if is_direct_node && !has_desc => 4,
        Navigation::Parent | Navigation::Ancestor | Navigation::Nearest => 5,
        Navigation::Field(_) | Navigation::Child if edge.target.element == MatchElement::Token => 6,
        Navigation::Field(_) | Navigation::Child => 7,
        Navigation::Prev
        | Navigation::Next
        | Navigation::Prior
        | Navigation::Before
        | Navigation::After
        | Navigation::Leading => 8,
        Navigation::Descendant => 9,
    };
    let seal_rank = match edge.seal {
        Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_) | Seal::Count(_) => 0,
        Seal::Absent => 1,
    };
    let kind_width = if edge.target.kinds.is_empty() {
        usize::MAX
    } else {
        edge.target.kinds.len()
    };
    (axis_rank, seal_rank, kind_width)
}

/// Compile one `MatchCondition`, precompiling any regex and collecting distinct fact reads.
fn compile_condition(cond: &MatchCondition) -> Result<CompiledCondition, DirectCompileError> {
    let regex = if matches!(cond.comparison, Comparison::Matches | Comparison::Excludes) {
        let MatchValue::Bytes(pattern) = &cond.right else {
            return Err(DirectCompileError::InvalidRegex);
        };
        ConditionRegex::Pattern(
            Regex::new(pattern.as_ref()).map_err(|_error| DirectCompileError::InvalidRegex)?,
        )
    } else {
        ConditionRegex::None
    };

    let mut reads = BTreeSet::new();
    collect_value_reads(&cond.left, &mut reads);
    collect_value_reads(&cond.right, &mut reads);

    Ok(CompiledCondition {
        condition: cond.clone(),
        regex,
        reads: reads.into_iter().collect(),
    })
}

/// Collect all `(slot, SyntaxProperty)` fact reads required by `value`.
fn collect_value_reads(value: &MatchValue, out: &mut BTreeSet<(Count, SyntaxProperty)>) {
    match value {
        MatchValue::Read(slot, MatchProperty::Fact(prop)) => {
            let _inserted = out.insert((*slot, *prop));
        }
        MatchValue::StripPrefix(inner, _) | MatchValue::StripSuffix(inner, _) => {
            collect_value_reads(inner, out);
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => {
            collect_value_reads(left, out);
            collect_value_reads(right, out);
        }
        MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
            collect_series_reads(series, out);
        }
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..)
        | MatchValue::SameSet(..) => {}
    }
}

/// Collect fact reads inside a window `Series`.
fn collect_series_reads(series: &Series, out: &mut BTreeSet<(Count, SyntaxProperty)>) {
    match series {
        Series::Start(_) => {}
        Series::Column(slot, prop) => {
            let _inserted = out.insert((*slot, *prop));
        }
        Series::Difference(left, right) | Series::PriorMax(left, right) => {
            collect_series_reads(left, out);
            collect_series_reads(right, out);
        }
    }
}

/// Whether `property` expands into `SyntaxValue::Items` rows.
const fn is_collection_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::BindingTarget
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Derive a safe up-front directory prefix gate if every clause constrains its file path prefix.
fn compute_directory_gate(clauses: &[CompiledClause]) -> DirectoryGate {
    if clauses.is_empty() {
        return DirectoryGate::Prefixes(Box::new([]));
    }
    let mut prefixes = BTreeSet::new();
    for clause in clauses {
        let Some(prefix) = clause_required_prefix(&clause.file_guards) else {
            return DirectoryGate::AllDirectories;
        };
        let _inserted = prefixes.insert(prefix);
    }
    DirectoryGate::Prefixes(prefixes.into_iter().map(String::into_boxed_str).collect())
}

/// Execution stage rank ensuring expansions precede zero-fact checks, CFG precedes semantics, and windows run last.
fn condition_stage(cond: &CompiledCondition) -> u8 {
    let expands_collection = cond
        .reads
        .iter()
        .any(|(_, prop)| is_collection_property(*prop) == Flag::Raised);
    if expands_collection || matches!(cond.condition.right, MatchValue::Path(_)) {
        0
    } else if value_has_window(&cond.condition.left) == Flag::Raised
        || value_has_window(&cond.condition.right) == Flag::Raised
    {
        4
    } else if cond.reads.is_empty() {
        1
    } else if cond.reads.iter().any(|(_, prop)| {
        matches!(
            prop,
            SyntaxProperty::FlowPath
                | SyntaxProperty::FlowReachable
                | SyntaxProperty::FlowImplicitReturn
        )
    }) {
        2
    } else {
        3
    }
}

/// Extract a guaranteed literal path prefix from a clause's file-only guards when sound.
fn clause_required_prefix(guards: &[CompiledCondition]) -> Option<String> {
    for guard in guards {
        if guard.condition.comparison == Comparison::Equal
            && matches!(
                guard.condition.left,
                MatchValue::Read(_, MatchProperty::File)
            )
            && let MatchValue::Bytes(expected) = &guard.condition.right
        {
            return Some(expected.as_ref().to_owned());
        }
        if guard.condition.comparison == Comparison::Matches
            && matches!(
                guard.condition.left,
                MatchValue::Read(_, MatchProperty::File)
            )
            && let MatchValue::Bytes(pattern) = &guard.condition.right
            && let Some(anchored) = pattern.as_ref().strip_prefix('^')
            && !anchored.contains('|')
        {
            let mut literal = String::new();
            let mut chars = anchored.chars().peekable();
            while let Some(ch) = chars.next() {
                if !(ch.is_ascii_alphanumeric() || matches!(ch, '/' | '_' | '-')) {
                    break;
                }
                if matches!(chars.peek(), Some('?' | '*' | '{')) {
                    break;
                }
                literal.push(ch);
            }
            if let Some((dir_prefix, _)) = literal.rsplit_once('/')
                && !dir_prefix.is_empty()
            {
                return Some(format!("{dir_prefix}/"));
            }
        }
    }
    None
}
