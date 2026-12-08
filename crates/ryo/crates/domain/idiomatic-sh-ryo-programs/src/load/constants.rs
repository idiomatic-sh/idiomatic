//! Wire names, seed spellings, and refusal constants for rule loading.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring point for one `Load::load` call.
pub(crate) const LOAD_POINT: PointName = point_literal(b"programs.load");

/// Measuring point around the injected parser.
pub(crate) const LOAD_PARSE_POINT: PointName = point_literal(b"programs.load.parse");

/// Measuring point around the injected lowering.
pub(crate) const LOAD_LOWER_POINT: PointName = point_literal(b"programs.load.lower");

/// Measuring point around assembling `Programs`.
pub(crate) const LOAD_ASSEMBLE_POINT: PointName = point_literal(b"programs.load.assemble");

/// Measuring point for one `Bind::bind` call.
pub(crate) const BIND_POINT: PointName = point_literal(b"programs.bind");

/// Measuring point around binding one rule.
pub(crate) const BIND_RULE_POINT: PointName = point_literal(b"programs.bind.rule");

/// Measurement count name for input items.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Measurement count name for output items.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");

/// Outcome label for an accepted rule.
pub(crate) const ACCEPTED: OutcomeName = outcome_literal(b"accepted");

/// Outcome label for a refused rule.
pub(crate) const REFUSED: OutcomeName = outcome_literal(b"refused");

/// Link relation names seeded into every load dictionary.
pub(crate) const LINK_WORDS: [&[u8]; 3] =
    [b"next-token", b"matching-delimiter", b"enclosing-delimiter"];

/// Empty byte spelling used for the ordinary empty word and the reserved absent sentinel.
pub(crate) const EMPTY_BYTES: &[u8] = b"";

/// Diagnostic message used when a rule query is blank or missing before parsing.
pub(crate) const MISSING_QUERY_MESSAGE: &str = "no query";
