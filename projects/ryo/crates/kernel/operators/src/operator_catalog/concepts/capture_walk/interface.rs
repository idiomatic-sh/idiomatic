//! Enumerate matching slots of one borrowed UTF-8 path.
use super::types::{PathFragment, PatternFragment, SlotRange};

use ryo_table::table::types::Count;

/// Traversal state shared by every recursive split of a path.
pub(crate) struct CaptureWalkService<'a, Visit> {
    /// Original path for computing absolute offsets.
    pub(crate) path: PathFragment<'a>,
    /// Characters that an ordinary slot cannot consume.
    pub(crate) separators: PathFragment<'a>,
    /// Active UTF-8 ranges, restored after each split.
    pub(crate) slots: &'a mut Vec<SlotRange>,
    /// Consumer of each complete slot assignment.
    pub(crate) each: Visit,
}

/// Enumerate matching slots of one borrowed UTF-8 path.
pub(crate) trait CaptureWalkServicePort {
    /// Visit every matching split of the path from a UTF-8 byte offset in encounter order.
    fn walk(&mut self, pattern: PatternFragment<'_>, position: Count);
}

impl<'a, Visit>
    From<(
        PathFragment<'a>,
        PathFragment<'a>,
        &'a mut Vec<SlotRange>,
        Visit,
    )> for CaptureWalkService<'a, Visit>
{
    fn from(
        (path, separators, slots, each): (
            PathFragment<'a>,
            PathFragment<'a>,
            &'a mut Vec<SlotRange>,
            Visit,
        ),
    ) -> Self {
        Self {
            path,
            separators,
            slots,
            each,
        }
    }
}
