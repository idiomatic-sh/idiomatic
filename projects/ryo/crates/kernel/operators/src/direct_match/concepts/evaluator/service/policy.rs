//! Scoped attribute directive resolution, dense slot lookup, file-guard checks, and value sharing.

use super::super::schema::{
    AttributeDecision, BoundLookup, NearestDirective, SharedBytes, SpanWidth,
};
use super::super::types::{CondEvalScratch, EvalCtx, FactEntry, WinScalar};
use crate::direct_match::concepts::matched_hits::schema::{HitHeader, MatchedHits};
use crate::direct_match::concepts::program_ir::schema::{CompiledPolicy, SlotAncCount};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::schema::{
    BoundSlot, CompiledCondition, CompiledOrGroup, DirectHit, DirectProgramBody, RuleOrdinal,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{
    DirectiveEffect, DirectiveTarget, ScopedDirective,
};
use ryo_language::{ByteSpan, Flag};
use ryo_plan::pattern_plan::types::PolicyScope;
use ryo_relations::table::types::Count;
use std::rc::Rc;

impl WinScalar {
    /// Share this window scalar in O(1) without duplicating backing bytes.
    #[inline]
    pub(super) fn share(&self) -> Self {
        match self {
            Self::Number(num) => Self::Number(*num),
            Self::Bytes(bytes) => Self::Bytes(SharedBytes(Rc::clone(&bytes.0))),
        }
    }
}

impl FactEntry {
    /// Share this materialized fact entry with an expanded row in O(1) without deep cloning.
    #[inline]
    pub(super) fn share(&self) -> Self {
        Self {
            slot: self.slot,
            prop: self.prop,
            val: Rc::clone(&self.val),
        }
    }
}

/// Test whether `name` matches any target diagnostic name inside `policy`.
#[inline]
fn policy_names_target(policy: &CompiledPolicy, name: SourceBytes<'_>) -> Flag {
    let CompiledPolicy::SuppressAttributes { targets, .. } = policy else {
        return Flag::Lowered;
    };
    for target in targets {
        if target.as_bytes() == name.0 {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Evaluate innermost-span scoped attribute directive precedence for `policy` covering `span`.
///
/// Ties on equal span width resolve to the last directive in source order, matching
/// `directives.iter().rev().min_by_key(|d| d.scope.end - d.scope.start)` semantics exactly.
pub(super) fn decide_scoped_directives(
    directives: &[ScopedDirective],
    policy: &CompiledPolicy,
    span: ByteSpan,
) -> AttributeDecision {
    let mut nearest_specific = NearestDirective::Absent;
    let mut nearest_all_warnings = NearestDirective::Absent;
    for dir in directives.iter().rev() {
        if dir.scope.start > span.start || dir.scope.end < span.end {
            continue;
        }
        let width = SpanWidth(dir.scope.end.0.saturating_sub(dir.scope.start.0));
        match &dir.target {
            DirectiveTarget::Named(name) => {
                if policy_names_target(policy, SourceBytes(name.as_bytes())) == Flag::Raised {
                    let is_inner = match nearest_specific {
                        NearestDirective::Absent => true,
                        NearestDirective::Found { width: prev, .. } => width < prev,
                    };
                    if is_inner {
                        nearest_specific = NearestDirective::Found {
                            width,
                            effect: dir.effect,
                        };
                    }
                }
            }
            DirectiveTarget::AllWarnings => {
                let is_inner = match nearest_all_warnings {
                    NearestDirective::Absent => true,
                    NearestDirective::Found { width: prev, .. } => width < prev,
                };
                if is_inner {
                    nearest_all_warnings = NearestDirective::Found {
                        width,
                        effect: dir.effect,
                    };
                }
            }
        }
    }
    match nearest_specific {
        NearestDirective::Found {
            effect: DirectiveEffect::Suppress,
            ..
        } => AttributeDecision::Suppress,
        NearestDirective::Found {
            effect: DirectiveEffect::Deny,
            ..
        } => AttributeDecision::Publish,
        NearestDirective::Absent
        | NearestDirective::Found {
            effect: DirectiveEffect::Warn,
            ..
        } => match nearest_all_warnings {
            NearestDirective::Found {
                effect: DirectiveEffect::Suppress,
                ..
            } => AttributeDecision::Suppress,
            NearestDirective::Absent
            | NearestDirective::Found {
                effect: DirectiveEffect::Warn | DirectiveEffect::Deny,
                ..
            } => AttributeDecision::Publish,
        },
    }
}

/// Resolve the scope byte span for a scoped attribute suppression check.
pub(super) fn resolve_attribute_span<N>(
    owner: PolicyScope,
    bindings: &[BoundSlot<N>],
    cand: DirectHit,
) -> Result<ByteSpan, WalkError>
where
    N: Copy,
{
    match owner {
        PolicyScope::Binding(idx) => {
            let BoundLookup::Found(owner_slot) = find_bound_slot(bindings, idx) else {
                return Err(WalkError::Library);
            };
            Ok(ByteSpan {
                start: owner_slot.start,
                end: owner_slot.end,
            })
        }
        PolicyScope::Finding => Ok(ByteSpan {
            start: cand.start,
            end: cand.end,
        }),
    }
}

/// Look up `slot` inside `bindings` in O(1) when slots are dense-indexed, scanning remaining slots otherwise.
#[inline]
pub(super) fn find_bound_slot<N>(bindings: &[BoundSlot<N>], slot: Count) -> BoundLookup<N>
where
    N: Copy,
{
    if let Some(&bound) = bindings.get(slot.0)
        && bound.slot == slot
    {
        return BoundLookup::Found(bound);
    }
    for &bound in bindings {
        if bound.slot == slot {
            return BoundLookup::Found(bound);
        }
    }
    BoundLookup::Absent
}

impl<'a> CondEvalScratch<'a> {
    /// Returns [`Flag::Raised`] if every file-level guard in `branch` succeeds under `ctx`.
    pub(super) fn file_branch_holds(
        &mut self,
        branch: &'a [CompiledCondition],
        ctx: &EvalCtx<'_, ()>,
    ) -> Flag {
        for guard in branch {
            if self.eval_cond(guard, ctx).is_err() {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Returns [`Flag::Raised`] if at least one branch in `group` holds under `ctx`.
    pub(super) fn file_or_group_holds(
        &mut self,
        group: &'a CompiledOrGroup,
        ctx: &EvalCtx<'_, ()>,
    ) -> Flag {
        for branch in &group.0 {
            if self.file_branch_holds(branch, ctx) == Flag::Raised {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

/// Return whether finalized hits for `rule` may stream out in bounded chunks mid-walk.
#[inline]
pub(super) fn is_rule_chunk_streamable(body: &DirectProgramBody, rule: RuleOrdinal) -> Flag {
    match body.rule_chunk_streamable.get(rule.0) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Report whether `hits` contains zero structural hits.
#[inline]
pub(super) const fn hits_is_empty<Node>(hits: &MatchedHits<Node>) -> Flag {
    if hits.headers.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Slice the bound capture slots belonging to `header` inside `hits`.
#[inline]
pub(super) fn hits_bindings_of<Node>(
    hits: &MatchedHits<Node>,
    header: HitHeader,
) -> Result<&[BoundSlot<Node>], WalkError> {
    let Ok(start) = usize::try_from(header.bindings_start.0) else {
        return Err(WalkError::Library);
    };
    let end = start
        .checked_add(usize::from(header.bindings_len.0))
        .ok_or(WalkError::Library)?;
    hits.bindings.get(start..end).ok_or(WalkError::Library)
}

/// Slice the precomputed `SlotAncCount` entries belonging to `header` inside `hits`.
#[inline]
pub(super) fn hits_anc_counts_of<Node>(
    hits: &MatchedHits<Node>,
    header: HitHeader,
) -> Result<&[SlotAncCount], WalkError> {
    let Ok(start) = usize::try_from(header.anc_start.0) else {
        return Err(WalkError::Library);
    };
    let end = start
        .checked_add(usize::from(header.anc_len.0))
        .ok_or(WalkError::Library)?;
    hits.anc_counts.get(start..end).ok_or(WalkError::Library)
}

/// Release `bindings` memory immediately after evaluator consumption to bound peak RSS.
#[inline]
pub(super) fn release_hit_bindings<Node>(hits: &mut MatchedHits<Node>) {
    hits.headers.clear();
    hits.bindings = Vec::new();
    hits.anc_counts.clear();
}
