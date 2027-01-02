//! Extent span projection, line-index, shared exclusion/earliest tracking, and hit recording.

use super::super::schema::{
    AuditRequest, BindingsView, BoundLookup, EvalProjectedHit, EvalSpanKey, ExcludedKey,
    GovernedHit, HitAnchor, HitKey, PublishedHit, RecordAction,
};
use super::super::types::{ExtentTrack, ExtractExtentOutcome, OutState};
use super::policy;
use crate::direct_match::concepts::program_ir::schema::{CompiledPolicy, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::{CompiledClause, DirectHit};
use ryo_language::{Flag, Offset};
use ryo_plan::pattern_plan::types::{MatchExtent, SpanBound};
use ryo_relations::table::types::Count;

/// Convert a `usize` byte index into a `u32` `Offset` or return `Err(())` on overflow.
#[inline]
fn offset_from_usize(byte_pos: Count) -> Result<Offset, ()> {
    let Ok(raw) = u32::try_from(byte_pos.0) else {
        return Err(());
    };
    Ok(Offset(raw))
}

/// Convert an `Offset` into a saturated `usize` for line-start binary search.
#[inline]
fn offset_to_usize_sat(off: Offset) -> Count {
    Count(match usize::try_from(off.0) {
        Ok(val) => val,
        Err(_) => usize::MAX,
    })
}

/// Lazily populate the physical line-start byte offsets for `src`.
#[inline]
pub(super) fn populate_lines(src: SourceBytes<'_>, line_starts: &mut Vec<Count>) {
    if !line_starts.is_empty() {
        return;
    }
    line_starts.push(Count(0));
    let mut next_allowed = 0_usize;
    for pos in memchr::memchr2_iter(b'\n', b'\r', src.0) {
        if pos < next_allowed {
            continue;
        }
        next_allowed = if src.0.get(pos) == Some(&b'\r') && src.0.get(pos + 1) == Some(&b'\n') {
            pos + 2
        } else {
            pos + 1
        };
        line_starts.push(Count(next_allowed));
    }
}

/// Lazily populate and return the physical line-start byte offsets for `src`.
#[inline]
pub(super) fn ensure_lines<'s>(
    src: SourceBytes<'_>,
    line_starts: &'s mut Vec<Count>,
) -> &'s [Count] {
    populate_lines(src, line_starts);
    line_starts
}

/// Compute logical line count from a `line_starts` slice built by `ensure_lines`.
#[inline]
pub(super) fn logical_line_count_from_starts(src: SourceBytes<'_>, line_starts: &[Count]) -> Count {
    if src.0.is_empty() {
        Count(0)
    } else if matches!(src.0.last(), Some(b'\n' | b'\r')) {
        Count(line_starts.len().saturating_sub(1))
    } else {
        Count(line_starts.len())
    }
}

/// Return whether projecting `clause.extent` requires the physical line-start index.
#[inline]
pub(super) const fn extent_needs_lines(extent: MatchExtent) -> Flag {
    if matches!(
        extent,
        MatchExtent::Line
            | MatchExtent::ExcludeLine
            | MatchExtent::Bounds(SpanBound::LineStart(_) | SpanBound::NextLine(_), _)
            | MatchExtent::Bounds(_, SpanBound::LineStart(_) | SpanBound::NextLine(_))
            | MatchExtent::ExcludeBounds(SpanBound::LineStart(_) | SpanBound::NextLine(_), _)
            | MatchExtent::ExcludeBounds(_, SpanBound::LineStart(_) | SpanBound::NextLine(_))
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Resolve one `SpanBound` endpoint against `bindings` and `line_starts`.
fn resolve_bound<N>(
    bound: SpanBound,
    bindings: BindingsView<'_, N>,
    src: SourceBytes<'_>,
    line_starts: &[Count],
) -> Result<Offset, ()>
where
    N: Copy,
{
    let slot_of = |slot: Count| match policy::find_bound_slot(bindings, slot) {
        BoundLookup::Found(entry) => Ok(entry),
        BoundLookup::Absent => Err(()),
    };
    match bound {
        SpanBound::Start(slot) => Ok(slot_of(slot)?.start),
        SpanBound::End(slot) => Ok(slot_of(slot)?.end),
        SpanBound::LineStart(slot) => {
            let entry = slot_of(slot)?;
            let line = line_starts.partition_point(|st| st.0 <= offset_to_usize_sat(entry.start).0);
            let off = line_starts.get(line.checked_sub(1).ok_or(())?).ok_or(())?.0;
            offset_from_usize(Count(off))
        }
        SpanBound::NextLine(slot) => {
            let entry = slot_of(slot)?;
            let target = Offset(entry.end.0.saturating_sub(1).max(entry.start.0));
            let line = line_starts.partition_point(|st| st.0 <= offset_to_usize_sat(target).0);
            let off = match line_starts.get(line) {
                Some(st) => st.0,
                None => src.0.len(),
            };
            offset_from_usize(Count(off))
        }
    }
}

/// Project bound capture slots into a candidate `PublishedHit` according to `clause.extent`.
pub(super) fn project<N>(
    clause: &CompiledClause,
    bindings: BindingsView<'_, N>,
    src: SourceBytes<'_>,
    line_starts: &[Count],
) -> EvalProjectedHit<N>
where
    N: Copy,
{
    let BoundLookup::Found(first) = policy::find_bound_slot(bindings, Count(0)) else {
        return EvalProjectedHit::Skip;
    };
    let span_res = match clause.extent {
        MatchExtent::Exclude(_)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Keyed(_) => Ok((first.start, first.end)),
        MatchExtent::Line | MatchExtent::ExcludeLine => {
            let line = line_starts.partition_point(|st| st.0 <= offset_to_usize_sat(first.start).0);
            let line_start = match line.checked_sub(1).and_then(|idx| line_starts.get(idx)) {
                Some(st) => st.0,
                None => return EvalProjectedHit::Skip,
            };
            let mut line_end = match line_starts.get(line) {
                Some(st) => st.0,
                None => src.0.len(),
            };
            if line_end > line_start && src.0.get(line_end - 1) == Some(&b'\n') {
                line_end -= 1;
            }
            if line_end > line_start && src.0.get(line_end - 1) == Some(&b'\r') {
                line_end -= 1;
            }
            offset_from_usize(Count(line_start))
                .and_then(|lo| offset_from_usize(Count(line_end)).map(|hi| (lo, hi)))
        }
        MatchExtent::Span(slot) | MatchExtent::ExcludeSpan(slot) => {
            match policy::find_bound_slot(bindings, slot) {
                BoundLookup::Found(other) => {
                    Ok((first.start.min(other.start), first.end.max(other.end)))
                }
                BoundLookup::Absent => Err(()),
            }
        }
        MatchExtent::Bounds(lo, hi) | MatchExtent::ExcludeBounds(lo, hi) => {
            resolve_bound(lo, bindings, src, line_starts).and_then(|start_off| {
                resolve_bound(hi, bindings, src, line_starts).map(|end_off| (start_off, end_off))
            })
        }
    };
    let Ok((start, end)) = span_res else {
        return EvalProjectedHit::Skip;
    };
    if start > end {
        return EvalProjectedHit::Skip;
    }
    let id_slot = match clause.extent {
        MatchExtent::Keyed(slot) | MatchExtent::Exclude(slot) => slot,
        MatchExtent::ExcludeSpan(_)
        | MatchExtent::ExcludeLine
        | MatchExtent::ExcludeBounds(..)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Line
        | MatchExtent::Span(_)
        | MatchExtent::Bounds(..) => Count(0),
    };
    let BoundLookup::Found(anchor_slot) = policy::find_bound_slot(bindings, id_slot) else {
        return EvalProjectedHit::Skip;
    };
    let anchor = match anchor_slot.node {
        DirectBoundNode::Node(node) => HitAnchor::Node(node),
        DirectBoundNode::Token { owner, .. } => HitAnchor::Token(owner),
        DirectBoundNode::Leaf => HitAnchor::Leaf,
    };
    EvalProjectedHit::Hit(PublishedHit {
        hit: DirectHit {
            rule: clause.rule,
            id: anchor_slot.id,
            start,
            end,
        },
        anchor,
    })
}

impl ExtentTrack {
    /// Report whether any exclusion or earliest-span filter has been recorded.
    #[inline]
    pub(super) fn has_filters(&self) -> Flag {
        if !self.excluded.is_empty() || !self.earliest.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Return whether `hit` survives recorded exclusions and earliest-span constraints.
    #[inline]
    pub(super) fn hit_survives(&self, hit: DirectHit) -> Flag {
        let hk = HitKey {
            rule: hit.rule,
            id: hit.id,
        };
        let sk = EvalSpanKey {
            start: hit.start,
            end: hit.end,
        };
        let ok = !self.excluded.contains(&ExcludedKey { hit: hk, span: sk })
            && self.earliest.get(&hk).is_none_or(|&first| first == sk);
        if ok { Flag::Raised } else { Flag::Lowered }
    }

    /// Record exclusion or earliest-span tracking for `hit`.
    pub(super) fn record_extent(
        &mut self,
        extent: MatchExtent,
        hit: DirectHit,
    ) -> ExtractExtentOutcome {
        let hk = HitKey {
            rule: hit.rule,
            id: hit.id,
        };
        let sk = EvalSpanKey {
            start: hit.start,
            end: hit.end,
        };
        if matches!(
            extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            self.excluded.extend([ExcludedKey { hit: hk, span: sk }]);
            return ExtractExtentOutcome::Excluded;
        }
        if extent == MatchExtent::First {
            let entry = self.earliest.entry(hk).or_insert(sk);
            if sk < *entry {
                *entry = sk;
            }
        }
        ExtractExtentOutcome::Continue
    }
}

impl<N> OutState<N>
where
    N: Copy,
{
    /// Project `bindings` for `clause` and record or defer the resulting candidate finding.
    pub(super) fn record_projected<'a>(
        &mut self,
        clause: &'a CompiledClause,
        cid: ClauseId,
        bindings: BindingsView<'_, N>,
        src: SourceBytes<'_>,
        line_starts: &[Count],
    ) -> RecordAction<'a, N> {
        let EvalProjectedHit::Hit(cand) = project(clause, bindings, src, line_starts) else {
            return RecordAction::Done;
        };
        if self.track.record_extent(clause.extent, cand.hit) == ExtractExtentOutcome::Excluded {
            return RecordAction::Done;
        }
        match &clause.policy {
            CompiledPolicy::Unconditional => {
                self.published.push(cand);
                RecordAction::Done
            }
            CompiledPolicy::Comments(_) => {
                self.governed.push(GovernedHit {
                    published: cand,
                    clause: cid,
                });
                RecordAction::Done
            }
            CompiledPolicy::AuditComments(_) => {
                self.audits.push(AuditRequest {
                    rule: cand.hit.rule,
                    clause: cid,
                });
                RecordAction::Done
            }
            CompiledPolicy::SuppressAttributes { owner, .. } => RecordAction::CheckSuppress {
                policy: &clause.policy,
                owner: *owner,
                cand,
            },
        }
    }

    /// Project an exclusion clause hit and record its key in `self.track.excluded`.
    pub(super) fn record_excluded(
        &mut self,
        clause: &CompiledClause,
        bindings: BindingsView<'_, N>,
        src: SourceBytes<'_>,
        line_starts: &[Count],
    ) {
        let EvalProjectedHit::Hit(cand) = project(clause, bindings, src, line_starts) else {
            return;
        };
        let hit = cand.hit;
        self.track.excluded.extend([ExcludedKey {
            hit: HitKey {
                rule: hit.rule,
                id: hit.id,
            },
            span: EvalSpanKey {
                start: hit.start,
                end: hit.end,
            },
        }]);
    }
}
