//! Wire names for rule binding measurements.

use instrumentation::{CountName, OutcomeName, count_literal, outcome_literal};

/// Measurement count name for input bindings.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Measurement count name for accepted bindings.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");

/// Outcome label for an accepted binding.
pub(crate) const ACCEPTED: OutcomeName = outcome_literal(b"accepted");

/// Outcome label for a refused binding.
pub(crate) const REFUSED: OutcomeName = outcome_literal(b"refused");
