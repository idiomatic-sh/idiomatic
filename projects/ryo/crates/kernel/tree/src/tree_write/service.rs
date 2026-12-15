//! Publish the final grammar summary from the ordered posting index.
use crate::tree_read::types::{FileColumns, FileTreePoint, MaskWord};
use ryo_table::table::types::Count;
/// Finalizes one parser's presence summary after posting publication.
#[derive(Clone)]
pub(super) struct TreeWriteService<I> {
    /// The same measurement kit as the worker.
    instruments: I,
}
impl<I: instrumentation::Instruments> TreeWriteService<I> {
    /// Bind the worker's measurements once.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: instrumentation::Instruments> TreeWriteServicePort for TreeWriteService<I> {
    fn present(&self, columns: &mut FileColumns, kinds: Count) {
        let publish = || {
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

use super::interface::TreeWriteServicePort;
