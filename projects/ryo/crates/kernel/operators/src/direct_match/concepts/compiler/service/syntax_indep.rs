//! Compile-time classification of syntax-independent rules that remain sound on rejected files.

use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{DynNeedleTarget, SlotTarget};
use crate::direct_match::concepts::vm_ir::trie::FusedBucket;
use crate::direct_match::schema::binding_root::BindingRootClause;
use crate::direct_match::schema::internal::{CompiledPolicy, TokenRootPresence};
use crate::direct_match::schema::{ClauseId, CompiledClause};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{
    LineSpatialFilter, MatchElement, MatchExtent, MatchProperty, MatchValue, Series,
};

/// Reusable scratch stack for checking whether clauses are syntax-independent without per-clause allocation.
struct SyntaxIndepChecker<'a> {
    /// Reusable value traversal stack.
    value_stack: Vec<&'a MatchValue>,
}

impl<'a> SyntaxIndepChecker<'a> {
    /// Return `Flag::Raised` if `root` references any syntax-tree-only property (`Op`, `AncestorCount`, `ChildCount`).
    fn value_uses_syntax_tree(&mut self, root: &'a MatchValue) -> Flag {
        self.value_stack.clear();
        if self.value_stack.capacity() > 64 {
            self.value_stack.shrink_to(64);
        }
        self.value_stack.push(root);
        while let Some(val) = self.value_stack.pop() {
            match val {
                MatchValue::Read(_, MatchProperty::Op)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..) => return Flag::Raised,
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner)
                | MatchValue::Maximum(Series::Value(inner))
                | MatchValue::DistinctCount(Series::Value(inner)) => self.value_stack.push(inner),
                MatchValue::Tuple(items) => self.value_stack.extend(items.iter()),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    self.value_stack.push(lhs);
                    self.value_stack.push(rhs);
                }
                MatchValue::Read(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::Between(..)
                | MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_) => {}
            }
        }
        Flag::Lowered
    }

    /// Return `Flag::Raised` if `clause` depends solely on file/line/flat-token lexical information.
    fn clause_is_syntax_independent(
        &mut self,
        clause: &'a CompiledClause,
        is_flat_token: Flag,
    ) -> Flag {
        if !matches!(clause.line_spatial, LineSpatialFilter::Any)
            || !clause.anc_count_queries.is_empty()
            || !matches!(
                clause.policy,
                CompiledPolicy::Unconditional | CompiledPolicy::Comments(_)
            )
            || matches!(
                clause.extent,
                MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
            )
        {
            return Flag::Lowered;
        }
        for op in &clause.vm.ops {
            let op_ok = matches!(
                op,
                VmOp::CaptureWhole { .. }
                    | VmOp::CapturePattern { .. }
                    | VmOp::CheckPrefix { .. }
                    | VmOp::ExcludePrefix { .. }
                    | VmOp::CheckSource { .. }
                    | VmOp::CheckLine { .. }
                    | VmOp::CheckRegex { .. }
                    | VmOp::EndSub
                    | VmOp::Emit
            ) || (is_flat_token == Flag::Raised
                && matches!(
                    op,
                    VmOp::CheckFact { .. }
                        | VmOp::CheckFactNum { .. }
                        | VmOp::CheckFactBytes { .. }
                        | VmOp::CheckFactOr { .. }
                        | VmOp::CheckJoin { .. }
                        | VmOp::CheckTupleSet { .. }
                ))
                || matches!(
                    op,
                    VmOp::DescendantAxis(desc)
                        if desc.element == MatchElement::Token
                            && desc.stops.is_empty()
                            && matches!(desc.dyn_needle, DynNeedleTarget::Absent)
                );
            if !op_ok {
                return Flag::Lowered;
            }
        }
        for cond in clause.conditions.iter().chain(
            clause
                .or_groups
                .iter()
                .flat_map(|group| group.0.iter())
                .flat_map(|branch| branch.iter()),
        ) {
            if (is_flat_token == Flag::Lowered && !cond.reads.is_empty())
                || self.value_uses_syntax_tree(&cond.condition.left) == Flag::Raised
                || self.value_uses_syntax_tree(&cond.condition.right) == Flag::Raised
            {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }
}

/// Compute per-rule syntax-independence flags (`Flag::Raised` iff every emit clause is file/line/flat-token
/// syntax-independent and the rule has no exclude clauses).
pub(super) fn compute_syntax_independent_rules(
    rule_count: usize,
    clauses: &[CompiledClause],
    file_clauses: &[ClauseId],
    line_clauses: &[ClauseId],
    rule_exclude_clauses: &[Vec<ClauseId>],
) -> Box<[Flag]> {
    let mut is_file_or_line = vec![Flag::Lowered; clauses.len()];
    for &cid in file_clauses.iter().chain(line_clauses.iter()) {
        if let Some(slot) = is_file_or_line.get_mut(cid.0) {
            *slot = Flag::Raised;
        }
    }
    let mut has_emit = vec![Flag::Lowered; rule_count];
    let mut all_indep = vec![Flag::Raised; rule_count];
    let mut checker = SyntaxIndepChecker {
        value_stack: Vec::with_capacity(8),
    };
    for (idx, clause) in clauses.iter().enumerate() {
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        ) {
            continue;
        }
        let rule_idx = clause.rule.0;
        if let Some(seen) = has_emit.get_mut(rule_idx) {
            *seen = Flag::Raised;
        }
        let is_lexical_token = if matches!(
            &clause.token_root,
            TokenRootPresence::Token(tr)
                if tr.has_owner_kinds == Flag::Lowered
                    && tr.has_req_anc == Flag::Lowered
                    && tr.has_req_proper_anc == Flag::Lowered
                    && clause.needs_ancestors == Flag::Lowered
                    && clause.uses_index == Flag::Lowered
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let root_ok = is_file_or_line.get(idx).copied() == Some(Flag::Raised)
            || is_lexical_token == Flag::Raised;
        let indep = root_ok
            && checker.clause_is_syntax_independent(clause, is_lexical_token) == Flag::Raised;
        if !indep && let Some(flag) = all_indep.get_mut(rule_idx) {
            *flag = Flag::Lowered;
        }
    }
    let mut out = vec![Flag::Lowered; rule_count];
    for rule_idx in 0..rule_count {
        let no_excludes = rule_exclude_clauses
            .get(rule_idx)
            .is_some_and(Vec::is_empty);
        if has_emit.get(rule_idx).copied() == Some(Flag::Raised)
            && all_indep.get(rule_idx).copied() == Some(Flag::Raised)
            && no_excludes
            && let Some(dst) = out.get_mut(rule_idx)
        {
            *dst = Flag::Raised;
        }
    }
    out.into_boxed_slice()
}

/// Walk sub-phase owning a clause's root visits for chunk-local streaming deduplication.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClauseStreamPhase {
    /// Clause cannot guarantee chunk-local deduplication across chunk boundaries.
    NonStreamable,
    /// Preorder AST node-root visit (flushed only between distinct AST nodes).
    AstNode,
    /// Binding-root indexed visit (flushed only between distinct binding nodes).
    BindingRoot,
    /// AST-owned token-root visit (flushed only between distinct owner AST nodes).
    AstToken,
    /// Flat token-root visit (flushed only between distinct token spans).
    FlatToken,
    /// Current-line `line_dispatch` visit (flushed only between distinct lines).
    LineDirect,
}

/// Per-rule accumulated streaming phase classification across emit clauses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleStreamState {
    /// No emit clauses observed yet for this rule.
    Empty,
    /// All emit clauses seen so far share this single streamable phase.
    Phase(ClauseStreamPhase),
    /// At least one clause disqualifies chunk streaming or spans multiple phases.
    Disqualified,
}

/// Return `Flag::Raised` iff `clause` binds capture slot `0` strictly on root register `0`.
fn clause_binds_slot0_only_on_root(clause: &CompiledClause) -> Flag {
    let mut saw_slot0 = Flag::Lowered;
    for op in &clause.vm.ops {
        if let VmOp::CaptureWhole { reg, slot } = op
            && slot.0 == 0
        {
            if *reg != 0 {
                return Flag::Lowered;
            }
            saw_slot0 = Flag::Raised;
        } else if let VmOp::CapturePattern {
            reg,
            slot: SlotTarget::Slot(slot),
            ..
        } = op
            && slot.0 == 0
        {
            if *reg != 0 {
                return Flag::Lowered;
            }
            saw_slot0 = Flag::Raised;
        } else {
            // Non-slot-0 operations do not bind finding identity slot 0.
        }
    }
    saw_slot0
}

/// Return `Flag::Raised` iff any condition or `or`-group branch on `clause` uses a file-stream operator.
fn clause_has_file_stream_cond(clause: &CompiledClause) -> Flag {
    let has_stream = clause
        .conditions
        .iter()
        .chain(
            clause
                .or_groups
                .iter()
                .flat_map(|group| group.0.iter())
                .flat_map(|branch| branch.iter()),
        )
        .any(|cond| cond.meta.has_file_stream == Flag::Raised);
    if has_stream {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Inputs required to classify per-rule chunk-streaming eligibility at pack compile time.
pub(super) struct ChunkStreamInputs<'a> {
    /// Total compiled rule count.
    pub(super) rule_count: usize,
    /// Flat compiled clause array.
    pub(super) clauses: &'a [CompiledClause],
    /// Indexed binding-root clauses.
    pub(super) binding_root_clauses: &'a [BindingRootClause],
    /// File-root clause ordinals.
    pub(super) file_clauses: &'a [ClauseId],
    /// Current-line fused dispatch bucket.
    pub(super) line_dispatch: &'a FusedBucket,
    /// Preceding-line fused dispatch bucket (`Prev` -> target `i + 1`).
    pub(super) line_prev_dispatch: &'a FusedBucket,
    /// Following-line fused dispatch bucket (`Next` -> target `i - 1`).
    pub(super) line_next_dispatch: &'a FusedBucket,
    /// Per-rule exclude clause lists.
    pub(super) rule_exclude_clauses: &'a [Vec<ClauseId>],
}

/// Classify each compiled clause into its owning walk sub-phase for chunk-local dedup.
fn classify_clause_phases(inputs: &ChunkStreamInputs<'_>) -> Vec<ClauseStreamPhase> {
    let mut phases = vec![ClauseStreamPhase::AstNode; inputs.clauses.len()];
    for br in inputs.binding_root_clauses {
        if let Some(slot) = phases.get_mut(br.cid.0) {
            *slot = ClauseStreamPhase::BindingRoot;
        }
    }
    for &cid in inputs.file_clauses {
        if let Some(slot) = phases.get_mut(cid.0) {
            *slot = ClauseStreamPhase::NonStreamable;
        }
    }
    for cid in inputs.line_dispatch.clauses() {
        if let Some(slot) = phases.get_mut(cid.0) {
            *slot = ClauseStreamPhase::LineDirect;
        }
    }
    for cid in inputs
        .line_prev_dispatch
        .clauses()
        .chain(inputs.line_next_dispatch.clauses())
    {
        if let Some(slot) = phases.get_mut(cid.0) {
            *slot = ClauseStreamPhase::NonStreamable;
        }
    }
    for (idx, clause) in inputs.clauses.iter().enumerate() {
        if let TokenRootPresence::Token(tr) = &clause.token_root
            && let Some(slot) = phases.get_mut(idx)
        {
            *slot = if tr.flat_scope == Flag::Raised {
                ClauseStreamPhase::FlatToken
            } else {
                ClauseStreamPhase::AstToken
            };
        }
    }
    phases
}

/// Compute per-rule chunk-streaming flags (`Flag::Raised` iff every finalized hit of the rule is
/// guaranteed free of exclusions, `MatchExtent::First`, windows, audit interactions, and
/// cross-chunk duplicate anchors).
pub(super) fn compute_chunk_streamable_rules(inputs: &ChunkStreamInputs<'_>) -> Box<[Flag]> {
    let has_audit_clauses = if inputs
        .clauses
        .iter()
        .any(|cl| matches!(cl.policy, CompiledPolicy::AuditComments(_)))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let phases = classify_clause_phases(inputs);
    let mut rule_states = vec![RuleStreamState::Empty; inputs.rule_count];
    for (idx, clause) in inputs.clauses.iter().enumerate() {
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        ) {
            continue;
        }
        let Some(state) = rule_states.get_mut(clause.rule.0) else {
            continue;
        };
        let phase = phases
            .get(idx)
            .copied()
            .unwrap_or(ClauseStreamPhase::NonStreamable);
        let policy_ok = match clause.policy {
            CompiledPolicy::Unconditional | CompiledPolicy::SuppressAttributes { .. } => {
                Flag::Raised
            }
            CompiledPolicy::Comments(_) => {
                if has_audit_clauses == Flag::Lowered {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            CompiledPolicy::AuditComments(_) => Flag::Lowered,
        };
        let clause_ok = phase != ClauseStreamPhase::NonStreamable
            && policy_ok == Flag::Raised
            && !matches!(clause.extent, MatchExtent::First | MatchExtent::Keyed(_))
            && clause.has_window == Flag::Lowered
            && clause_has_file_stream_cond(clause) == Flag::Lowered
            && clause_binds_slot0_only_on_root(clause) == Flag::Raised;
        if !clause_ok {
            *state = RuleStreamState::Disqualified;
            continue;
        }
        match *state {
            RuleStreamState::Empty => *state = RuleStreamState::Phase(phase),
            RuleStreamState::Phase(existing) if existing == phase => {}
            RuleStreamState::Phase(_) | RuleStreamState::Disqualified => {
                *state = RuleStreamState::Disqualified;
            }
        }
    }

    let mut out = vec![Flag::Lowered; inputs.rule_count];
    for (rule_idx, state) in rule_states.into_iter().enumerate() {
        let no_excludes = inputs
            .rule_exclude_clauses
            .get(rule_idx)
            .is_some_and(Vec::is_empty);
        if no_excludes
            && matches!(state, RuleStreamState::Phase(_))
            && let Some(dst) = out.get_mut(rule_idx)
        {
            *dst = Flag::Raised;
        }
    }
    out.into_boxed_slice()
}
