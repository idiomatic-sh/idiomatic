//! Enumerate matching slots of one borrowed UTF-8 path.
use super::types::{PathFragment, PatternFragment, SlotRange};

use ryo_table::table::types::Count;

/// Traversal state shared by every recursive split of a path.
#[derive(Clone, Copy, Debug)]
pub struct CaptureWalkService<Path = (), Slots = (), Visit = ()> {
    /// Original path for computing absolute offsets.
    pub(crate) path: Path,
    /// Characters that an ordinary slot cannot consume.
    pub(crate) separators: Path,
    /// Active UTF-8 ranges, restored after each split.
    pub(crate) slots: Slots,
    /// Consumer of each complete slot assignment.
    pub(crate) each: Visit,
}

/// Enumerate matching slots of one borrowed UTF-8 path.
pub trait CaptureWalkServicePort {
    /// Visit every matching split of the path from a UTF-8 byte offset in encounter order.
    fn walk(&mut self, pattern: PatternFragment<'_>, position: Count);
}

impl Default for CaptureWalkService {
    fn default() -> Self {
        Self {
            path: (),
            separators: (),
            slots: (),
            each: (),
        }
    }
}

// The worker selects this stateless implementation via its associated session.
// Only the live inputs need storage, regardless of which policy issued the loan.
impl<'a, Policy, Visit>
    From<(
        &Policy,
        PathFragment<'a>,
        PathFragment<'a>,
        &'a mut Vec<SlotRange>,
        Visit,
    )> for CaptureWalkService<PathFragment<'a>, &'a mut Vec<SlotRange>, Visit>
{
    fn from(
        (_, path, separators, slots, each): (
            &Policy,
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
