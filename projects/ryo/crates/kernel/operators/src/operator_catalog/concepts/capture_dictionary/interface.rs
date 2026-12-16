//! Resolve a file or dictionary entry and intern its selected captures.
use super::types::{CaptureLookup, SlotOrdinal};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::capture_walk::interface::CaptureWalkServicePort as CaptureTraversal;
use crate::operator_catalog::concepts::capture_walk::types::{PathFragment, PatternFragment};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::types::{CellKind, CellWord};

/// Bind one dictionary lookup session to a worker-selected strategy.
pub trait CaptureDictionaryServicePort: Sized {
    /// Instrumentation retained by this policy.
    type Kit: Instruments;
    /// Borrow the recorder for measurements at the operation boundary.
    fn observer(&self) -> &Self::Kit;
    /// Traversal selected for all dictionary sessions.
    type Traversal: CaptureTraversal;
    /// Borrow the traversal used to enumerate each spelling.
    fn traversal(&self) -> &Self::Traversal;

    /// Reuse the same file and slot scratch through a complete column.
    type Session<'a, File: FileResourcesServicePort + 'a>: CaptureDictionarySessionServicePort
        + From<(
            &'a Self,
            &'a mut File,
            PatternFragment<'a>,
            PathFragment<'a>,
            &'a [Option<SlotOrdinal>],
        )>
    where
        Self: 'a;
}
/// Resolve and intern the groups selected for this file.
pub trait CaptureDictionarySessionServicePort {
    /// Slot assignment strategy used to enumerate each dictionary spelling.
    type Traversal: CaptureTraversal;
    /// Skip absent or non-UTF-8 spellings. Refuse invalid dictionary identifiers.
    /// # Errors
    /// Returns invalid dictionary or file identifier failures.
    fn match_groups(
        &mut self,
        key: CellWord,
        kind: CellKind,
    ) -> Result<CaptureLookup, OperatorFault>;
}
