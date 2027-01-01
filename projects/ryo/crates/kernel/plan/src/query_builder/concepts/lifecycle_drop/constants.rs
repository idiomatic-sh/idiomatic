//! Closed empty sentinel string constant used during zero-allocation `Drop` dismantling.

/// Empty capture sentinel backing zero-allocation `Box<str>` replacement in `FactSeries::drop`.
pub(super) const EMPTY_CAPTURE: &str = "";
