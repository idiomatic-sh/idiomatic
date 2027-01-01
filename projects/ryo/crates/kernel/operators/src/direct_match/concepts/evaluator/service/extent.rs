//! Extent span projection, line-index, and hit-recording helpers for `evaluator`.

use super::super::schema::{
    AuditRequest, EvalProjectedHit, EvalSpanKey, ExcludedKey, GovernedHit, HitAnchor, HitKey,
    LogicalLineCount, PublishedHit, RawOffsetUsize, RecordAction,
};
use super::super::types::{ExtentProjector, OutState};
use crate::direct_match::concepts::program_ir::schema::{CompiledPolicy, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::{BoundSlot, CompiledClause, DirectHit};
use ryo_language::{Flag, Offset};
use ryo_plan::pattern_plan::types::{MatchExtent, SpanBound};
use ryo_relations::table::types::Count;

/// Convert a byte index into a `u32` `Offset` or return `Err(())` on overflow.
#[inline]
fn offset_from_usize(byte_pos: RawOffsetUsize) -> Result<Offset, ()> {
    let Ok(raw) = u32::try_from(byte_pos.0) else {
        return Err(());
    };
    Ok(Offset(raw))
}

/// Convert an `Offset` into a saturated `usize` for line-start binary search.
#[inline]
fn offset_to_usize_sat(off: Offset) -> RawOffsetUsize {
    match usize::try_from(off.0) {
        Ok(val) => RawOffsetUsize(val),
        Err(_) => RawOffsetUsize(usize::MAX),
    }
}

/// Build a compact `HitAnchor` from a `DirectBoundNode`.
#[inline]
fn hit_anchor_from_bound<N>(bound: DirectBoundNode<N>) -> HitAnchor<N> {
    match bound {
        DirectBoundNode::Node(node) => HitAnchor::Node(node),
        DirectBoundNode::Token { owner, .. } => HitAnchor::Token(owner),
        DirectBoundNode::Leaf => HitAnchor::Leaf,
    }
}

/// Lazily populate the physical line-start byte offsets for `src`.
#[inline]
pub(super) fn populate_lines(src: SourceBytes<'_>, line_starts: &mut Vec<Count>) {
    if line_starts.is_empty() {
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
pub(super) fn logical_line_count_from_starts(
    src: SourceBytes<'_>,
    line_starts: &[Count],
) -> LogicalLineCount {
    if src.0.is_empty() {
        LogicalLineCount(0)
    } else if matches!(src.0.last(), Some(b'\n' | b'\r')) {
        LogicalLineCount(line_starts.len().saturating_sub(1))
    } else {
        LogicalLineCount(line_starts.len())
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

impl<N> ExtentProjector<'_, N>
where
    N: Copy,
{
    /// Resolve one `SpanBound` endpoint against bound slots and the file line index.
    fn resolve_bound(&self, bound: SpanBound) -> Result<Offset, ()> {
        let find_slot = |slot: Count| {
            if let Some(&entry) = self.bindings.get(slot.0)
                && entry.slot == slot
            {
                return Ok(entry);
            }
            for &entry in self.bindings {
                if entry.slot == slot {
                    return Ok(entry);
                }
            }
            Err(())
        };
        match bound {
            SpanBound::Start(slot) => Ok(find_slot(slot)?.start),
            SpanBound::End(slot) => Ok(find_slot(slot)?.end),
            SpanBound::LineStart(slot) => {
                let bound_slot = find_slot(slot)?;
                let starts = self.line_starts;
                let line =
                    starts.partition_point(|st| st.0 <= offset_to_usize_sat(bound_slot.start).0);
                let off = starts.get(line.checked_sub(1).ok_or(())?).ok_or(())?.0;
                offset_from_usize(RawOffsetUsize(off))
            }
            SpanBound::NextLine(slot) => {
                let bound_slot = find_slot(slot)?;
                let starts = self.line_starts;
                let target = Offset(bound_slot.end.0.saturating_sub(1).max(bound_slot.start.0));
                let line = starts.partition_point(|st| st.0 <= offset_to_usize_sat(target).0);
                let off = match starts.get(line) {
                    Some(entry) => entry.0,
                    None => self.src.0.len(),
                };
                offset_from_usize(RawOffsetUsize(off))
            }
        }
    }

    /// Compute the projected span and anchor slot for `clause`, returning `Err(())` if invalid.
    fn project_clause(&self, clause: &CompiledClause) -> Result<PublishedHit<N>, ()> {
        let find_slot = |slot: Count| {
            if let Some(&entry) = self.bindings.get(slot.0)
                && entry.slot == slot
            {
                return Ok(entry);
            }
            for &entry in self.bindings {
                if entry.slot == slot {
                    return Ok(entry);
                }
            }
            Err(())
        };
        let first = find_slot(Count(0))?;
        let (start, end) = match clause.extent {
            MatchExtent::Exclude(_)
            | MatchExtent::First
            | MatchExtent::Single
            | MatchExtent::Keyed(_) => (first.start, first.end),
            MatchExtent::Line | MatchExtent::ExcludeLine => {
                let starts = self.line_starts;
                let line = starts.partition_point(|st| st.0 <= offset_to_usize_sat(first.start).0);
                let line_start = starts.get(line.checked_sub(1).ok_or(())?).ok_or(())?.0;
                let mut line_end = match starts.get(line) {
                    Some(entry) => entry.0,
                    None => self.src.0.len(),
                };
                if line_end > line_start && self.src.0.get(line_end - 1) == Some(&b'\n') {
                    line_end -= 1;
                }
                if line_end > line_start && self.src.0.get(line_end - 1) == Some(&b'\r') {
                    line_end -= 1;
                }
                (
                    offset_from_usize(RawOffsetUsize(line_start))?,
                    offset_from_usize(RawOffsetUsize(line_end))?,
                )
            }
            MatchExtent::Span(slot) | MatchExtent::ExcludeSpan(slot) => {
                let other = find_slot(slot)?;
                (first.start.min(other.start), first.end.max(other.end))
            }
            MatchExtent::Bounds(lo, hi) | MatchExtent::ExcludeBounds(lo, hi) => {
                (self.resolve_bound(lo)?, self.resolve_bound(hi)?)
            }
        };
        if start > end {
            return Err(());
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
        let anchor_slot = find_slot(id_slot)?;
        Ok(PublishedHit {
            hit: DirectHit {
                rule: clause.rule,
                id: anchor_slot.id,
                start,
                end,
            },
            anchor: hit_anchor_from_bound(anchor_slot.node),
        })
    }
}

/// Project bound capture slots into a candidate `PublishedHit` according to `clause.extent`.
pub(super) fn project<N>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    line_starts: &[Count],
) -> EvalProjectedHit<N>
where
    N: Copy,
{
    let projector = ExtentProjector {
        bindings,
        src,
        line_starts,
    };
    match projector.project_clause(clause) {
        Ok(hit) => EvalProjectedHit::Hit(hit),
        Err(()) => EvalProjectedHit::Skip,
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
        bindings: &[BoundSlot<N>],
        src: SourceBytes<'_>,
        line_starts: &[Count],
    ) -> RecordAction<'a, N> {
        let EvalProjectedHit::Hit(cand) = project(clause, bindings, src, line_starts) else {
            return RecordAction::Done;
        };
        let hit = cand.hit;
        let hk = HitKey {
            rule: hit.rule,
            id: hit.id,
        };
        let sk = EvalSpanKey {
            start: hit.start,
            end: hit.end,
        };
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            self.excluded.extend([ExcludedKey { hit: hk, span: sk }]);
            return RecordAction::Done;
        }
        if clause.extent == MatchExtent::First {
            let entry = self.earliest.entry(hk).or_insert(sk);
            if sk < *entry {
                *entry = sk;
            }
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
                    rule: hit.rule,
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

    /// Project an exclusion clause hit and record its key in `self.excluded`.
    pub(super) fn record_excluded(
        &mut self,
        clause: &CompiledClause,
        bindings: &[BoundSlot<N>],
        src: SourceBytes<'_>,
        line_starts: &[Count],
    ) {
        let EvalProjectedHit::Hit(cand) = project(clause, bindings, src, line_starts) else {
            return;
        };
        let hit = cand.hit;
        self.excluded.extend([ExcludedKey {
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
