//! Compile-time classification of syntax-independent rules that remain sound on rejected files.

use super::classify;
use crate::direct_match::concepts::compiler_vm::constants::VALUE_STACK_RETAIN_CAP;
use crate::direct_match::concepts::compiler_vm::schema::{ChunkStreamInputs, SyntaxIndepChecker};
use crate::direct_match::concepts::compiler_vm::types::{ClauseStreamPhase, RuleStreamState};
use crate::direct_match::concepts::program_ir::schema::{
    CompiledPolicy, TokenRootPresence, TokenRootVm,
};
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, DynNeedleTarget};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::schema::CompiledClause;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{
    LineSpatialFilter, MatchElement, MatchExtent, MatchProperty, MatchValue, Series,
};

/// Return `Flag::Raised` if `root` references any syntax-tree-only property (`Op`, `AncestorCount`, `ChildCount`).
pub(super) fn value_uses_syntax_tree<'a>(
    checker: &mut SyntaxIndepChecker<'a>,
    root: &'a MatchValue,
) -> Flag {
    checker.value_stack.clear();
    if checker.value_stack.capacity() > VALUE_STACK_RETAIN_CAP {
        checker.value_stack.shrink_to(VALUE_STACK_RETAIN_CAP);
    }
    checker.value_stack.push(root);
    while let Some(val) = checker.value_stack.pop() {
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
            | MatchValue::DistinctCount(Series::Value(inner)) => checker.value_stack.push(inner),
            MatchValue::Tuple(items) => checker.value_stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                checker.value_stack.push(lhs);
                checker.value_stack.push(rhs);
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

/// Return `Flag::Raised` if `clause`'s metadata permits syntax-independent execution.
fn clause_meta_is_syntax_independent(clause: &CompiledClause) -> Flag {
    if matches!(clause.line_spatial, LineSpatialFilter::Any)
        && clause.anc_count_queries.is_empty()
        && matches!(
            clause.policy,
            CompiledPolicy::Unconditional | CompiledPolicy::Comments(_)
        )
        && !matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        )
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` if `op` is sound on rejected files without a syntax tree.
fn op_ok_without_syntax_tree(op: &VmOp) -> Flag {
    let ok = matches!(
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
    ) || matches!(
        op,
        VmOp::DescendantAxis(desc)
            if desc.element == MatchElement::Token
                && desc.stops.is_empty()
                && matches!(desc.dyn_needle, DynNeedleTarget::Absent)
    );
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Return `Flag::Raised` if a file/line-root `clause` depends solely on lexical information.
pub(super) fn file_or_line_clause_is_syntax_independent<'a>(
    checker: &mut SyntaxIndepChecker<'a>,
    clause: &'a CompiledClause,
) -> Flag {
    if clause_meta_is_syntax_independent(clause) == Flag::Lowered {
        return Flag::Lowered;
    }
    for op in &clause.vm.ops {
        if op_ok_without_syntax_tree(op) == Flag::Lowered {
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
        if !cond.reads.is_empty()
            || value_uses_syntax_tree(checker, &cond.condition.left) == Flag::Raised
            || value_uses_syntax_tree(checker, &cond.condition.right) == Flag::Raised
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Return `Flag::Raised` if a lexical flat-token `clause` depends solely on lexical token information.
pub(super) fn lexical_token_clause_is_syntax_independent<'a>(
    checker: &mut SyntaxIndepChecker<'a>,
    clause: &'a CompiledClause,
) -> Flag {
    if clause_meta_is_syntax_independent(clause) == Flag::Lowered {
        return Flag::Lowered;
    }
    for op in &clause.vm.ops {
        let ok = op_ok_without_syntax_tree(op) == Flag::Raised
            || matches!(
                op,
                VmOp::CheckFact { .. }
                    | VmOp::CheckFactOr { .. }
                    | VmOp::CheckJoin { .. }
                    | VmOp::CheckTupleSet(_)
            );
        if !ok {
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
        if value_uses_syntax_tree(checker, &cond.condition.left) == Flag::Raised
            || value_uses_syntax_tree(checker, &cond.condition.right) == Flag::Raised
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Compute per-rule syntax-independence flags (`Flag::Raised` iff every emit clause is file/line/flat-token
/// syntax-independent and the rule has no exclude clauses).
pub(super) fn compute_syntax_independent_rules(
    rule_count: Count,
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
    let mut has_emit = vec![Flag::Lowered; rule_count.0];
    let mut all_indep = vec![Flag::Raised; rule_count.0];
    let mut checker = SyntaxIndepChecker {
        value_stack: Vec::with_capacity(8),
    };
    for (idx, clause) in clauses.iter().enumerate() {
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            continue;
        }
        let rule_idx = clause.rule.0;
        if let Some(seen) = has_emit.get_mut(rule_idx) {
            *seen = Flag::Raised;
        }
        let is_lexical_token = matches!(
            &clause.token_root,
            TokenRootPresence::Token(tr)
                if matches!(tr.vm, TokenRootVm::ClauseVm)
                    && tr.has_owner_kinds == Flag::Lowered
                    && tr.has_req_anc == Flag::Lowered
                    && tr.has_req_proper_anc == Flag::Lowered
                    && clause.needs_ancestors == Flag::Lowered
                    && clause.uses_index == Flag::Lowered
        );
        let indep = if is_lexical_token {
            lexical_token_clause_is_syntax_independent(&mut checker, clause) == Flag::Raised
        } else if is_file_or_line.get(idx).copied() == Some(Flag::Raised) {
            file_or_line_clause_is_syntax_independent(&mut checker, clause) == Flag::Raised
        } else {
            false
        };
        if !indep && let Some(flag) = all_indep.get_mut(rule_idx) {
            *flag = Flag::Lowered;
        }
    }
    let mut out = vec![Flag::Lowered; rule_count.0];
    for rule_idx in 0..rule_count.0 {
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
    /// Iterate every clause ordinal indexed anywhere inside `bucket`.
    fn bucket_clauses(bucket: &FusedBucket) -> impl Iterator<Item = ClauseId> + '_ {
        bucket
            .exact
            .unique_clauses
            .iter()
            .copied()
            .chain(
                bucket
                    .regex_chunks
                    .iter()
                    .flat_map(|chunk| chunk.clauses.iter().copied()),
            )
            .chain(bucket.min_len.entries.iter().map(|&(_, cid)| cid))
            .chain(bucket.exclude_prefixes.entries.iter().map(|e| e.clause))
            .chain(bucket.exact_line.unique_clauses.iter().copied())
            .chain(bucket.owner_kind.unique_clauses.iter().copied())
            .chain(bucket.kind_only.iter().copied())
    }

    for cid in bucket_clauses(inputs.line_dispatch) {
        if let Some(slot) = phases.get_mut(cid.0) {
            *slot = ClauseStreamPhase::LineDirect;
        }
    }
    for cid in
        bucket_clauses(inputs.line_prev_dispatch).chain(bucket_clauses(inputs.line_next_dispatch))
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
    let mut rule_states = vec![RuleStreamState::Empty; inputs.rule_count.0];
    for (idx, clause) in inputs.clauses.iter().enumerate() {
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            continue;
        }
        let Some(state) = rule_states.get_mut(clause.rule.0) else {
            continue;
        };
        let phase = match phases.get(idx) {
            Some(&found) => found,
            None => ClauseStreamPhase::NonStreamable,
        };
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
        let slot0_root = match inputs.slot0_only_on_root.get(idx) {
            Some(&flag) => flag,
            None => Flag::Lowered,
        };
        let clause_ok = phase != ClauseStreamPhase::NonStreamable
            && policy_ok == Flag::Raised
            && !matches!(clause.extent, MatchExtent::First | MatchExtent::Keyed(_))
            && classify::has_window(clause.rows) == Flag::Lowered
            && slot0_root == Flag::Raised;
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

    let mut out = vec![Flag::Lowered; inputs.rule_count.0];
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
