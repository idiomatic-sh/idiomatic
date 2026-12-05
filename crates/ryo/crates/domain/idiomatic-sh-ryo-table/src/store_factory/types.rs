//! Worker allocation inputs.

use crate::table::types::Count;

/// The number of workers sharing the job memory budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkerShare(pub Count);
