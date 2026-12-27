//! Publish the final grammar summary from the ordered posting index.
use super::interface::TreeWriteServicePort;
use crate::tree_read::types::{
    CachedSpanBits, FileColumns, FileTreePoint, KindBits, MaskWord, Presence, SpanBits, SpanBounds,
    SpanValidity, TokenDemand, TokenState,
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
    fn begin_nodes_only(&self, columns: &mut FileColumns, source_length: Count) {
        columns.demand = TokenDemand::NodesOnly;
        columns.source_length = source_length;
        columns.tokens = TokenState::Deferred;
    }
    fn begin_with_tokens(&self, columns: &mut FileColumns, source_length: Count) {
        columns.demand = TokenDemand::WithTokens;
        columns.source_length = source_length;
        columns.tokens = TokenState::Materialized;
    }
    fn present(&self, columns: &mut FileColumns, kinds: Count) {
        let publish = || {
            let mut invalid = SpanBits::ZERO;
            for bounds in &mut columns.bounds {
                bounds.invalid = span_bits_from_bounds(bounds, columns.source_length);
                invalid.0 |= bounds.invalid.0;
            }
            columns.invalid = CachedSpanBits::Computed(invalid);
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
            present.resize(width.div_ceil(64_usize), MaskWord::ZERO);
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

/// Compute the four fault bits for one kind's recorded bounds at a consuming source length.
fn span_bits_from_bounds(bounds: &SpanBounds, length: Count) -> SpanBits {
    let bytes = u64::try_from(usize::from(length)).unwrap_or(u64::MAX);
    SpanBits(
        u8::from(bounds.own_text > bytes)
            | (u8::from(bounds.whole_text > bytes) << 1)
            | (u8::from(bounds.own_places > bytes) << 2)
            | (u8::from(bounds.whole_places > bytes) << 3),
    )
}

/// Decode span validity flags for own or whole tree extent.
fn span_validity_from_bits(SpanBits(flags): SpanBits, own: Presence) -> SpanValidity {
    let mask = match own {
        Presence::Present => 1,
        Presence::Absent => 2,
    };
    SpanValidity {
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

impl From<(&FileColumns, KindBits, Count)> for SpanBits {
    fn from((columns, kind, length): (&FileColumns, KindBits, Count)) -> Self {
        let Some(bounds) = columns.bounds.get(usize::from(u16::from(kind))) else {
            return Self::ZERO;
        };
        if length == columns.source_length && matches!(columns.invalid, CachedSpanBits::Computed(_))
        {
            return bounds.invalid;
        }
        // Classification can precede publication and replays can lend a shorter slice.
        span_bits_from_bounds(bounds, length)
    }
}

impl From<(&SpanBounds, Count)> for SpanBits {
    fn from((bounds, length): (&SpanBounds, Count)) -> Self {
        span_bits_from_bounds(bounds, length)
    }
}

impl From<(&FileColumns, KindBits, Count, Presence)> for SpanValidity {
    fn from((columns, kind, length, own): (&FileColumns, KindBits, Count, Presence)) -> Self {
        span_validity_from_bits(SpanBits::from((columns, kind, length)), own)
    }
}

/// A fast conservative check for readers that may skip entire buckets.
impl From<(&FileColumns, Count, Presence)> for SpanValidity {
    fn from((columns, length, own): (&FileColumns, Count, Presence)) -> Self {
        let flags = if length == columns.source_length
            && let CachedSpanBits::Computed(flags) = columns.invalid
        {
            flags
        } else {
            SpanBits(columns.bounds.iter().fold(0, |bits, bounds| {
                bits | span_bits_from_bounds(bounds, length).0
            }))
        };
        span_validity_from_bits(flags, own)
    }
}

impl From<(SpanBits, Presence)> for SpanValidity {
    fn from((bits, own): (SpanBits, Presence)) -> Self {
        span_validity_from_bits(bits, own)
    }
}
