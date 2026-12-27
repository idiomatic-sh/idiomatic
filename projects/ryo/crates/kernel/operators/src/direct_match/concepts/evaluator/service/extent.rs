//! Extent span projection, line-index, and hit-recording helpers for `evaluator`.

use super::super::types::{
    AuditRequest, EvalSpanKey, ExcludedKey, GovernedHit, HitAnchor, HitKey, OutState, ProjectedHit,
    PublishedHit, RecordAction, ScopedDirectivesCache,
};
use crate::direct_match::schema::internal::CompiledPolicy;
use crate::direct_match::schema::{BoundSlot, ClauseId, CompiledClause, DirectHit, SourceBytes};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Offset;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_plan::pattern_plan::types::{MatchExtent, SpanBound};
use ryo_table::table::types::Count;

/// Narrow read-only logical-line source shared by syntax trees and lexical-only rejected files.
pub(super) trait LogicalLineSource {
    /// Logical-line end offset for a construct starting at `offset`.
    fn logical_line_end(&self, offset: Offset) -> Offset;
}

/// Adapter exposing `SyntaxTreeServicePort::logical_line_end` as a `LogicalLineSource`.
#[derive(Clone, Copy)]
pub(super) struct TreeLineSource<'a, T>(pub(super) &'a T);

impl<T: SyntaxTreeServicePort> LogicalLineSource for TreeLineSource<'_, T> {
    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        self.0.logical_line_end(offset)
    }
}

/// Adapter exposing `LexicalFileServicePort::logical_line_end` as a `LogicalLineSource`.
#[derive(Clone, Copy)]
pub(super) struct LexicalLineSource<'a, L>(pub(super) &'a L);

impl<L: LexicalFileServicePort> LogicalLineSource for LexicalLineSource<'_, L> {
    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        self.0.logical_line_end(offset)
    }
}

/// Convert a byte index into a `u32` `Offset` or return `Err(())` on overflow.
#[inline]
fn offset_from_usize(byte_pos: usize) -> Result<Offset, ()> {
    let Ok(raw) = u32::try_from(byte_pos) else {
        return Err(());
    };
    Ok(Offset(raw))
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
pub(super) fn logical_line_count_from_starts(src: SourceBytes<'_>, line_starts: &[Count]) -> usize {
    if src.0.is_empty() {
        0_usize
    } else if matches!(src.0.last(), Some(b'\n' | b'\r')) {
        line_starts.len().saturating_sub(1_usize)
    } else {
        line_starts.len()
    }
}

/// Count logical lines in `bytes` using the canonical Stage-1 line-start definition (LF, CRLF, CR).
#[must_use]
pub fn count_logical_lines(bytes: &[u8]) -> u64 {
    if bytes.is_empty() {
        return 0_u64;
    }
    let mut lines = 0_u64;
    let mut next_allowed = 0_usize;
    for pos in memchr::memchr2_iter(b'\n', b'\r', bytes) {
        if pos < next_allowed {
            continue;
        }
        lines = lines.saturating_add(1_u64);
        next_allowed = if bytes.get(pos) == Some(&b'\r') && bytes.get(pos + 1_usize) == Some(&b'\n')
        {
            pos + 2_usize
        } else {
            pos + 1_usize
        };
    }
    if matches!(bytes.last(), Some(b'\n' | b'\r')) {
        lines
    } else {
        lines.saturating_add(1_u64)
    }
}

/// Construct an empty per-file evaluation accumulator.
pub(super) fn empty_out<N>() -> OutState<N> {
    OutState {
        published: Vec::new(),
        governed: Vec::new(),
        audits: Vec::new(),
        excluded: FxHashSet::default(),
        earliest: FxHashMap::default(),
        scoped_directives: ScopedDirectivesCache::Unloaded,
    }
}

/// Return whether projecting `clause.extent` requires the physical line-start index.
#[inline]
pub(super) const fn extent_needs_lines(extent: MatchExtent) -> ryo_language::Flag {
    if matches!(
        extent,
        MatchExtent::Line
            | MatchExtent::Bounds(SpanBound::LineStart(_) | SpanBound::NextLine(_), _,)
            | MatchExtent::Bounds(_, SpanBound::LineStart(_) | SpanBound::NextLine(_),)
    ) {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// Project `bindings` for `clause` and record or defer the resulting candidate finding.
pub(super) fn record_projected<'a, N>(
    clause: &'a CompiledClause,
    cid: ClauseId,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    line_starts: &[Count],
    out: &mut OutState<N>,
) -> RecordAction<'a, N>
where
    N: Copy,
{
    let ProjectedHit::Hit(cand) = project(clause, bindings, src, line_starts) else {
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
        MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
    ) {
        out.excluded.extend([ExcludedKey { hit: hk, span: sk }]);
        return RecordAction::Done;
    }
    if clause.extent == MatchExtent::First {
        let entry = out.earliest.entry(hk).or_insert(sk);
        if sk < *entry {
            *entry = sk;
        }
    }
    match &clause.policy {
        CompiledPolicy::Unconditional => {
            out.published.push(cand);
            RecordAction::Done
        }
        CompiledPolicy::Comments(_) => {
            out.governed.push(GovernedHit {
                published: cand,
                clause: cid,
            });
            RecordAction::Done
        }
        CompiledPolicy::AuditComments(_) => {
            out.audits.push(AuditRequest {
                rule: hit.rule,
                clause: cid,
            });
            RecordAction::Done
        }
        CompiledPolicy::SuppressAttributes { targets, owner } => RecordAction::CheckSuppress {
            targets,
            owner: *owner,
            cand,
        },
    }
}

/// Project an exclusion clause hit and record its key in `out.excluded`.
pub(super) fn record_excluded<N>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    line_starts: &[Count],
    out: &mut OutState<N>,
) where
    N: Copy,
{
    let ProjectedHit::Hit(cand) = project(clause, bindings, src, line_starts) else {
        return;
    };
    let hit = cand.hit;
    out.excluded.extend([ExcludedKey {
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

/// Borrowed projection context pairing bound slots with the precomputed physical line index.
struct ExtentProjector<'a, N> {
    /// Bound capture slots for the candidate row.
    bindings: &'a [BoundSlot<N>],
    /// Raw file source bytes.
    src: SourceBytes<'a>,
    /// Precomputed physical line-start byte offsets (populated when `extent_needs_lines` is raised).
    line_starts: &'a [Count],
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
                let line = starts.partition_point(|st| {
                    st.0 <= usize::try_from(bound_slot.start.0).unwrap_or(usize::MAX)
                });
                let off = starts.get(line.checked_sub(1).ok_or(())?).ok_or(())?.0;
                offset_from_usize(off)
            }
            SpanBound::NextLine(slot) => {
                let bound_slot = find_slot(slot)?;
                let starts = self.line_starts;
                let line = starts.partition_point(|st| {
                    st.0 <= usize::try_from(
                        bound_slot.end.0.saturating_sub(1).max(bound_slot.start.0),
                    )
                    .unwrap_or(usize::MAX)
                });
                let off = starts.get(line).map_or(self.src.0.len(), |entry| entry.0);
                offset_from_usize(off)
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
            MatchExtent::Line => {
                let starts = self.line_starts;
                let line = starts.partition_point(|st| {
                    st.0 <= usize::try_from(first.start.0).unwrap_or(usize::MAX)
                });
                let line_start = starts.get(line.checked_sub(1).ok_or(())?).ok_or(())?.0;
                let mut line_end = starts.get(line).map_or(self.src.0.len(), |entry| entry.0);
                if line_end > line_start && self.src.0.get(line_end - 1) == Some(&b'\n') {
                    line_end -= 1;
                }
                if line_end > line_start && self.src.0.get(line_end - 1) == Some(&b'\r') {
                    line_end -= 1;
                }
                (offset_from_usize(line_start)?, offset_from_usize(line_end)?)
            }
            MatchExtent::Span(slot) | MatchExtent::ExcludeSpan(slot) => {
                let other = find_slot(slot)?;
                (first.start.min(other.start), first.end.max(other.end))
            }
            MatchExtent::Bounds(lo, hi) => (self.resolve_bound(lo)?, self.resolve_bound(hi)?),
        };
        if start > end {
            return Err(());
        }
        let id_slot = match clause.extent {
            MatchExtent::Keyed(slot) | MatchExtent::Exclude(slot) => slot,
            MatchExtent::ExcludeSpan(_)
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
            anchor: HitAnchor::from(anchor_slot.node),
        })
    }
}

/// Project bound capture slots into a candidate `PublishedHit` according to `clause.extent`.
pub(super) fn project<N>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<N>],
    src: SourceBytes<'_>,
    line_starts: &[Count],
) -> ProjectedHit<N>
where
    N: Copy,
{
    let projector = ExtentProjector {
        bindings,
        src,
        line_starts,
    };
    match projector.project_clause(clause) {
        Ok(hit) => ProjectedHit::Hit(hit),
        Err(()) => ProjectedHit::Skip,
    }
}
