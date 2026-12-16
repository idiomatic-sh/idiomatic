//! Resolve a file or dictionary entry and intern its selected captures.
use super::types::{CaptureSpelling, CapturedGroups, SlotOrdinal};
use crate::operator_catalog::concepts::capture_walk::interface::CaptureWalkServicePort;
use crate::operator_catalog::concepts::capture_walk::types::{
    PathFragment, PatternFragment, SlotRange,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{CellKind, CellWord};

/// File-local capture state reused across the input column.
pub(crate) struct CaptureDictionaryService<'a, File> {
    /// The active file and dictionary.
    pub(crate) resources: &'a mut File,
    /// Pattern prepared for this column.
    pub(crate) pattern: PatternFragment<'a>,
    /// Optional path separator characters.
    pub(crate) separators: PathFragment<'a>,
    /// Selected positions in the pattern.
    pub(crate) captures: &'a [Option<SlotOrdinal>],
    /// Backtracking stack reused across paths.
    pub(crate) slots: Vec<SlotRange>,
    /// Mutable copy for interning while borrowing the same dictionary.
    pub(crate) spelling: CaptureSpelling,
}

/// Resolve a file or dictionary entry and intern its selected captures.
pub(crate) trait CaptureDictionaryServicePort {
    /// A traversal borrows the slot stack until the current path is exhausted.
    type Walk<'a, Visit>: CaptureWalkServicePort
        + From<(
            PathFragment<'a>,
            PathFragment<'a>,
            &'a mut Vec<SlotRange>,
            Visit,
        )>
    where
        Visit: FnMut(&[SlotRange]);
    /// Skip absent or non-UTF-8 spellings. Refuse invalid dictionary identifiers.
    fn match_groups(
        &mut self,
        key: CellWord,
        kind: CellKind,
    ) -> Result<Option<CapturedGroups>, OperatorFault>;
}

impl<'a, File>
    From<(
        &'a mut File,
        PatternFragment<'a>,
        PathFragment<'a>,
        &'a [Option<SlotOrdinal>],
    )> for CaptureDictionaryService<'a, File>
{
    fn from(
        (resources, pattern, separators, captures): (
            &'a mut File,
            PatternFragment<'a>,
            PathFragment<'a>,
            &'a [Option<SlotOrdinal>],
        ),
    ) -> Self {
        Self {
            resources,
            pattern,
            separators,
            captures,
            slots: Vec::new(),
            spelling: CaptureSpelling::default(),
        }
    }
}
