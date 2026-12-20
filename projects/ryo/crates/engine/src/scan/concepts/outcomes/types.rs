//! Completed and queued cross-file handovers for one rule.
use crate::file_visit::types::GroupKey;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{BindingPlace, CarriedInput, PartialRead, RequestPlace};
use core::ops::{Deref, DerefMut};

/// Ordered pending frontiers queued during file evaluation and emitted after `Carry`.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct QueuedFrontiers(pub Vec<QueuedFrontier>);

impl Deref for QueuedFrontiers {
    type Target = Vec<QueuedFrontier>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for QueuedFrontiers {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[QueuedFrontier]> for QueuedFrontiers {
    fn as_ref(&self) -> &[QueuedFrontier] {
        &self.0
    }
}

impl From<Vec<QueuedFrontier>> for QueuedFrontiers {
    fn from(value: Vec<QueuedFrontier>) -> Self {
        Self(value)
    }
}

impl IntoIterator for QueuedFrontiers {
    type Item = QueuedFrontier;
    type IntoIter = std::vec::IntoIter<QueuedFrontier>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a QueuedFrontiers {
    type Item = &'a QueuedFrontier;
    type IntoIter = core::slice::Iter<'a, QueuedFrontier>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// A failed carry supersedes any rows gathered before the failure.
#[derive(Debug)]
pub enum CutCarry {
    /// Every crossing is known empty.
    Empty,
    /// Inputs in crossing order.
    Rows(Vec<CarriedInput>),
    /// No input may be published for this carry.
    Refused(FileRefusal),
}

/// Whether a queued frontier is scoped to one prepared group's carry batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontierScope {
    /// Applies independently of any group carry batch.
    Unscoped,
    /// Scoped to the carry batch of one prepared group.
    Group(GroupKey),
}

/// Pending frontier queued during evaluation and emitted immediately after `Carry`.
#[derive(Debug)]
pub struct QueuedFrontier {
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
    /// Owning prepared group, used to scope carry failures to only the failed group.
    pub group: FrontierScope,
    /// Stored frontier status.
    pub kind: QueuedFrontierKind,
}

/// Owned payload of a queued frontier.
#[derive(Debug)]
pub enum QueuedFrontierKind {
    /// Carried crossing inputs plus partial reads.
    Rows {
        /// Crossing inputs in cut order.
        inputs: Vec<CarriedInput>,
        /// Dependent partial reads.
        partial: Vec<PartialRead>,
    },
    /// Proved empty with partial reads.
    Empty {
        /// Dependent partial reads.
        partial: Vec<PartialRead>,
    },
    /// Syntax rejected.
    SyntaxRejected,
    /// Rule refused.
    Refused(FileRefusal),
}
