//! Resolve a file or dictionary entry and intern its selected captures.
use super::types::{CaptureLookup, CaptureSpelling, SlotOrdinal};
use crate::operator_catalog::concepts::capture_walk::interface::CaptureWalkServicePort;
use crate::operator_catalog::concepts::capture_walk::types::{
    PathFragment, PatternFragment, SlotRange,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{CellKind, CellWord};

/// Reuse the configured traversal for every dictionary and file lookup.
#[derive(Clone, Copy, Debug)]
pub struct CaptureDictionaryService<Traversal>(pub Traversal);

/// Exclusive file state and traversal selected for this dictionary.
#[derive(Debug)]
pub struct DictionaryScan<'a, Policy, File> {
    /// Dictionary strategy retained by the worker.
    pub(crate) policy: &'a Policy,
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

/// Bind a splitting strategy to the active path and scratch stack.
pub trait CaptureTraversal: Sized {
    /// A traversal borrows the slot stack until the current path is exhausted.
    type Walk<'a, Visit>: CaptureWalkServicePort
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
/// Resolve and intern the groups selected for this file.
pub trait CaptureDictionaryServicePort {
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

impl<'a, Policy, File>
    From<(
        &'a Policy,
        &'a mut File,
        PatternFragment<'a>,
        PathFragment<'a>,
        &'a [Option<SlotOrdinal>],
    )> for CaptureDictionaryService<DictionaryScan<'a, Policy, File>>
{
    fn from(
        (policy, resources, pattern, separators, captures): (
            &'a Policy,
            &'a mut File,
            PatternFragment<'a>,
            PathFragment<'a>,
            &'a [Option<SlotOrdinal>],
        ),
    ) -> Self {
        Self(DictionaryScan {
            policy,
            resources,
            pattern,
            separators,
            captures,
            slots: Vec::new(),
            spelling: CaptureSpelling::default(),
        })
    }
}
