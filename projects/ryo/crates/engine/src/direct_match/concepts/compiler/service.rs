//! Compile declarative `MatchPlan` packs into flat O(1) kind dispatch and pre-parse gates.

use super::interface::CompilerServicePort;
use crate::direct_match::schema::{
    CapturePattern, ClauseId, CommentDirectiveGrammar, CompiledClause, CompiledCondition,
    CompiledEdge, CompiledPolicy, CompiledShape, ConditionRegex, DirectCompileError, DirectProgram,
    DirectoryGate, LineExact, LiteralScreen, SourceExact, is_file_only_condition, value_has_window,
};
use crate::direct_walk::schema::WalkAction;
use aho_corasick::dfa::DFA;
use instrumentation::{Instruments, PointName};
use regex::bytes::Regex;
use ryo_language::{Flag, GrammarClosure, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, EmissionPolicy, MatchClause, MatchCondition, MatchElement, MatchPlan,
    MatchProperty, MatchValue, Navigation, Seal, Series, StructuralMatch, StructuralTest,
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
    /// Deduplicated literal needles for the Aho-Corasick pre-screen DFA.
    needles: Vec<Box<[u8]>>,
    /// Index of each distinct needle in `needles`.
    needle_ids: BTreeMap<Box<[u8]>, usize>,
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

    let (grammar_children, descend) = build_descent_tables(
        grammar,
        max_kind,
        &active_root_kinds,
        &any_kind_clauses,
        has_token_roots,
        &mut clauses,
    );

    let directory_gate = compute_directory_gate(&clauses);
    let literal_screen = if state.needles.is_empty() {
        LiteralScreen::Disabled
    } else {
        let dfa =
            DFA::new(&state.needles).map_err(|_error| DirectCompileError::LiteralAutomaton)?;
        LiteralScreen::Dfa {
            dfa: Box::new(dfa),
            pattern_count: state.needles.len(),
        }
    };
    let comment_grammar = match state.comment_spec {
        None => CommentDirectiveGrammar::Unused,
        Some((directive, entry)) => CommentDirectiveGrammar::Active {
            directive: Regex::new(&directive).map_err(|_error| DirectCompileError::InvalidRegex)?,
            entry: Regex::new(&entry).map_err(|_error| DirectCompileError::InvalidRegex)?,
        },
    };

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
        grammar_children: grammar_children.into_boxed_slice(),
        directory_gate,
        literal_screen,
        comment_grammar,
    })
}

/// Precompute grammar reachability, pack-wide descent actions, and per-clause descent masks.
fn build_descent_tables(
    grammar: &[GrammarClosure],
    max_kind: usize,
    active_root_kinds: &[Flag],
    any_kind_clauses: &[ClauseId],
    has_token_roots: Flag,
    clauses: &mut [CompiledClause],
) -> (Vec<Box<[KindBits]>>, Vec<WalkAction>) {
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
    }
    (grammar_children, descend)
}

/// Compile one `MatchClause` into a `CompiledClause`.
fn compile_clause(
    rule: usize,
    clause: &MatchClause,
    state: &mut PackState,
    max_kind: &mut usize,
) -> Result<CompiledClause, DirectCompileError> {
    let mut needs_tokens = Flag::Lowered;
    let mut literal_groups = Vec::new();
    let root = compile_shape(
        &clause.root,
        state,
        max_kind,
        &mut needs_tokens,
        &mut literal_groups,
        Flag::Raised,
    )?;

    let mut file_guards = Vec::new();
    let mut conditions = Vec::new();
    let mut has_window = Flag::Lowered;
    let mut has_collection = Flag::Lowered;

    for cond in &clause.conditions {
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
        if is_file_only_condition(cond) == Flag::Raised {
            file_guards.push(compiled);
        } else {
            if cond.comparison == Comparison::Equal
                && let (MatchValue::Read(_, MatchProperty::Text), MatchValue::Bytes(word))
                | (MatchValue::Bytes(word), MatchValue::Read(_, MatchProperty::Text)) =
                    (&cond.left, &cond.right)
            {
                let bytes = word.as_ref().as_bytes();
                if !bytes.is_empty() {
                    let id = state.intern_needle(bytes);
                    literal_groups.push(Box::new([id]));
                }
            }
            conditions.push(compiled);
        }
    }

    let policy = match &clause.suppression {
        EmissionPolicy::Unconditional => CompiledPolicy::Unconditional,
        EmissionPolicy::Suppress(request) => CompiledPolicy::Suppress(request.clone()),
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
            CompiledPolicy::Comments(rule_name.as_ref().into())
        }
    };

    conditions.sort_by_key(condition_stage);
    let root_kinds = root.kinds.clone();
    Ok(CompiledClause {
        rule,
        root,
        extent: clause.extent,
        file_guards: file_guards.into_boxed_slice(),
        conditions: conditions.into_boxed_slice(),
        policy,
        literal_groups: literal_groups.into_boxed_slice(),
        needs_tokens,
        has_window,
        has_collection,
        root_kinds,
        descend_mask: Box::new([]),
    })
}

/// Compile one recursive `StructuralMatch` shape.
fn compile_shape(
    shape: &StructuralMatch,
    state: &mut PackState,
    max_kind: &mut usize,
    needs_tokens: &mut Flag,
    literal_groups: &mut Vec<Box<[usize]>>,
    positive_branch: Flag,
) -> Result<CompiledShape, DirectCompileError> {
    if shape.element != MatchElement::Node {
        *needs_tokens = Flag::Raised;
    }
    for &kind in &shape.kinds {
        *max_kind = (*max_kind).max(usize::from(u16::from(kind)) + 1);
    }

    let mut tags = Vec::new();
    let mut source_exact = SourceExact::Any;
    let mut line_exact = LineExact::Any;
    let mut line_head = Flag::Lowered;
    let mut matches = Vec::new();
    let mut excludes = Vec::new();
    let mut capture_pattern = CapturePattern::Whole;

    for test in &shape.tests {
        match test {
            StructuralTest::Tag(items) => tags.extend_from_slice(items),
            StructuralTest::Source(word) => {
                let bytes = word.as_ref().as_bytes();
                if positive_branch == Flag::Raised && !bytes.is_empty() {
                    let id = state.intern_needle(bytes);
                    literal_groups.push(Box::new([id]));
                }
                source_exact = SourceExact::Exact(bytes.into());
            }
            StructuralTest::Line(line) => line_exact = LineExact::Exact(*line),
            StructuralTest::LineHead => line_head = Flag::Raised,
            StructuralTest::Matches(pattern) => {
                matches.push(
                    Regex::new(pattern.as_ref())
                        .map_err(|_error| DirectCompileError::InvalidRegex)?,
                );
            }
            StructuralTest::Excludes(pattern) => {
                excludes.push(
                    Regex::new(pattern.as_ref())
                        .map_err(|_error| DirectCompileError::InvalidRegex)?,
                );
            }
            StructuralTest::Capture(pattern) => {
                capture_pattern = CapturePattern::Group(
                    Regex::new(pattern.as_ref())
                        .map_err(|_error| DirectCompileError::InvalidRegex)?,
                );
            }
        }
    }

    let mut edges = Vec::with_capacity(shape.edges.len());
    for edge in &shape.edges {
        if matches!(
            edge.navigation,
            Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
        ) {
            *needs_tokens = Flag::Raised;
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
        let target = compile_shape(
            &edge.target,
            state,
            max_kind,
            needs_tokens,
            literal_groups,
            child_positive,
        )?;
        edges.push(CompiledEdge {
            navigation: edge.navigation,
            through: edge.through.clone(),
            seal: edge.seal,
            target,
        });
    }

    Ok(CompiledShape {
        element: shape.element,
        kinds: shape.kinds.clone().into_boxed_slice(),
        tags: tags.into_boxed_slice(),
        source_exact,
        line_exact,
        line_head,
        matches: matches.into_boxed_slice(),
        excludes: excludes.into_boxed_slice(),
        capture_pattern,
        edges: edges.into_boxed_slice(),
        capture: shape.capture,
    })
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

/// Execution stage rank ensuring collection/path expansions precede coordinate checks.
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
        2
    } else {
        1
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
            && !has_top_level_alternation(anchored)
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

/// Check whether `pattern` contains an unescaped top-level `|` alternation.
fn has_top_level_alternation(pattern: &str) -> bool {
    let mut depth = 0_usize;
    let mut in_class = false;
    let mut escaped = false;
    for ch in pattern.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if in_class {
            if ch == ']' {
                in_class = false;
            }
            continue;
        }
        match ch {
            '[' => in_class = true,
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '|' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}
