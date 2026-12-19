//! Enumerate matching slots of one borrowed UTF-8 path.

use super::types::{PathFragment, PatternFragment, SlotRange};
use instrumentation::Instruments;
use ryo_table::table::types::Count;

/// Bind a splitting strategy to the active path and scratch stack.
pub trait CaptureWalkServicePort: Sized {
    /// Instrumentation retained by this policy.
    type Kit: Instruments;
    /// Borrow the recorder for measurements at the operation boundary.
    fn observer(&self) -> &Self::Kit;

    /// A traversal borrows the slot stack until the current path is exhausted.
    type Walk<'a, Visit>: CaptureWalkSessionServicePort
        + From<(
            &'a Self,
            PathFragment<'a>,
            PathFragment<'a>,
            &'a mut Vec<SlotRange>,
            Visit,
        )>
    where
        Self: 'a,
        Visit: FnMut(&[SlotRange]);
}
/// Enumerate matching slots of one borrowed UTF-8 path.
pub trait CaptureWalkSessionServicePort {
    /// Visit every matching split of the path from a UTF-8 byte offset in encounter order.
    fn walk(&mut self, pattern: PatternFragment<'_>, position: Count);
}
