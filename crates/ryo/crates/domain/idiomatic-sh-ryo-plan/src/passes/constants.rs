//! Column and instrumentation counter spellings owned by the marking passes.

use instrumentation::{CountName, count_literal};

/// Output column written by an axis step for each discovered relative.
pub(crate) const RELATED_COLUMN: &str = "related";

/// Head tag marking a legacy `["col", name, alias]` constant list.
pub(crate) const LEGACY_COL_TAG: &str = "col";

/// Measurement counter name for marked step counts.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");
