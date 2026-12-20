//! Publish the final grammar summary from the ordered posting index.
use super::interface::TreeWriteServicePort;
use crate::tree_read::types::{
    FileColumns, FileTreePoint, KindBits, MaskWord, Presence, SpanBits, SpanBounds, SpanValidity,
    TokenDemand, TokenState,
};
use instrumentation::Instruments;
use ryo_table::table::types::Count;
/// Finalizes one parser's presence summary after posting publication.
#[derive(Clone)]
pub(super) struct TreeWriteService<I> {
    /// The same measurement kit as the worker.
    instruments: I,
}
impl<I: Instruments> TreeWriteService<I> {
    /// Bind the worker's measurements once.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> TreeWriteServicePort for TreeWriteService<I> {
    fn begin(&self, columns: &mut FileColumns, demand: TokenDemand, source_length: Count) {
        columns.demand = demand;
        columns.source_length = source_length;
        columns.tokens = match demand {
            TokenDemand::NodesOnly => TokenState::Deferred,
            TokenDemand::WithTokens => TokenState::Materialized,
        };
    }
    fn present(&self, columns: &mut FileColumns, kinds: Count) {
        let publish = || {
            for bounds in &mut columns.bounds {
                bounds.invalid = SpanBits::from((&*bounds, columns.source_length));
            }
            let width = usize::from(kinds).max(
                columns
                    .topology
                    .by_kind
                    .offsets
                    .len()
                    .saturating_sub(1_usize),
            );
            let present = &mut columns.present.0;
            present.clear();
            present.resize(width.div_ceil(64_usize), MaskWord::default());
            for (kind_code, bounds) in columns
                .topology
                .by_kind
                .offsets
                .windows(2_usize)
                .enumerate()
            {
                if let &[start, end] = bounds
                    && end > start
                    && let Some(mask) = present.get_mut(kind_code / 64_usize)
                {
                    *mask = MaskWord::from(u64::from(*mask) | (1_u64 << (kind_code % 64_usize)));
                }
            }
        };
        self.instruments
            .measure(FileTreePoint::Present.into(), publish);
    }
}

impl From<(&FileColumns, KindBits, Count)> for SpanBits {
    fn from((columns, kind, length): (&FileColumns, KindBits, Count)) -> Self {
        let Some(bounds) = columns.bounds.get(usize::from(u16::from(kind))) else {
            return Self::default();
        };
        if length == columns.source_length {
            return bounds.invalid;
        }
        // Replay callers can lend a shorter byte slice than the parser visited.
        Self::from((bounds, length))
    }
}

impl From<(&SpanBounds, Count)> for SpanBits {
    fn from((bounds, length): (&SpanBounds, Count)) -> Self {
        let bytes = u64::try_from(usize::from(length)).unwrap_or(u64::MAX);
        Self(
            u8::from(bounds.own_text > bytes)
                | (u8::from(bounds.whole_text > bytes) << 1)
                | (u8::from(bounds.own_places > bytes) << 2)
                | (u8::from(bounds.whole_places > bytes) << 3),
        )
    }
}

impl From<(&FileColumns, KindBits, Count, Presence)> for SpanValidity {
    fn from((columns, kind, length, own): (&FileColumns, KindBits, Count, Presence)) -> Self {
        let flags = SpanBits::from((columns, kind, length)).0;
        let mask = match own {
            Presence::Present => 1,
            Presence::Absent => 2,
        };
        Self {
            invalid_text: if flags & mask == 0 {
                Presence::Absent
            } else {
                Presence::Present
            },
            invalid_places: if flags & (mask << 2) == 0 {
                Presence::Absent
            } else {
                Presence::Present
            },
        }
    }
}
