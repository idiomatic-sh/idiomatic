//! Wire names, seed spellings, and refusal constants for rule loading.

use instrumentation::{CountName, OutcomeName, count_literal, outcome_literal};

/// Wire spelling for `ProgramsPoint::Load`.
pub(crate) const LOAD_POINT_NAME: &[u8] = b"programs.load";

/// Wire spelling for `ProgramsPoint::LoadParse`.
pub(crate) const LOAD_PARSE_POINT_NAME: &[u8] = b"programs.load.parse";

/// Wire spelling for `ProgramsPoint::LoadLower`.
pub(crate) const LOAD_LOWER_POINT_NAME: &[u8] = b"programs.load.lower";

/// Wire spelling for `ProgramsPoint::LoadAssemble`.
pub(crate) const LOAD_ASSEMBLE_POINT_NAME: &[u8] = b"programs.load.assemble";

/// Wire spelling for `ProgramsPoint::Bind`.
pub(crate) const BIND_POINT_NAME: &[u8] = b"programs.bind";

/// Wire spelling for `ProgramsPoint::BindRule`.
pub(crate) const BIND_RULE_POINT_NAME: &[u8] = b"programs.bind.rule";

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
