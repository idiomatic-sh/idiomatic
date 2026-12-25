//! Extent span projection for matched structural bindings.

use super::condition::ensure_lines;
use crate::direct_match::schema::{BoundSlot, CompiledClause, DirectHit};
use ryo_language::Offset;
use ryo_plan::pattern_plan::types::MatchExtent;
use ryo_table::table::types::Count;

pub(super) fn project<N: Copy>(
    clause: &CompiledClause,
    bindings: &[BoundSlot<N>],
    src: &[u8],
    ls: &mut Vec<Count>,
) -> Option<DirectHit> {
    let first = bindings.iter().find(|s| s.slot == Count(0)).copied()?;
    let get = |s: Count| bindings.iter().find(|b| b.slot == s).copied();
    let (start, end) = match clause.extent {
        MatchExtent::Exclude(_)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Keyed(_) => (first.start, first.end),
        MatchExtent::Span(s) | MatchExtent::ExcludeSpan(s) => {
            let l = get(s)?;
            (first.start.min(l.start), first.end.max(l.end))
        }
        MatchExtent::FromLine(s) | MatchExtent::LineUntil(s) => {
            let l = get(s)?;
            let starts = ensure_lines(src, ls);
            let line = starts.partition_point(|st| {
                st.0 <= usize::try_from(first.start.0.min(l.start.0)).unwrap_or(usize::MAX)
            });
            (
                Offset(u32::try_from(starts.get(line.checked_sub(1)?)?.0).ok()?),
                if matches!(clause.extent, MatchExtent::LineUntil(_)) {
                    l.start
                } else {
                    first.end.max(l.end)
                },
            )
        }
        MatchExtent::ThroughLine(s) => {
            let l = get(s)?;
            let starts = ensure_lines(src, ls);
            let line = starts.partition_point(|st| {
                st.0 <= usize::try_from(l.end.0.saturating_sub(1).max(l.start.0))
                    .unwrap_or(usize::MAX)
            });
            (
                first.start,
                Offset(u32::try_from(starts.get(line).map_or(src.len(), |c| c.0)).ok()?),
            )
        }
        MatchExtent::Since(s) => (first.end, get(s)?.end),
        MatchExtent::Until(s) => (first.start, get(s)?.start),
        MatchExtent::Gap(s) => (first.end, get(s)?.start),
    };
    if start > end {
        return None;
    }
    let id_slot = match clause.extent {
        MatchExtent::Keyed(s) | MatchExtent::Exclude(s) => s,
        _ => Count(0),
    };
    Some(DirectHit {
        rule: clause.rule,
        id: get(id_slot)?.id,
        start,
        end,
    })
}
