//! Wire names, seed spellings, and refusal constants for rule loading.

/// Wire spelling for `ProgramsPoint::Load`.
pub(crate) const LOAD_POINT_NAME: &[u8] = b"programs.load";

/// Wire spelling for `ProgramsPoint::LoadParse`.
pub(crate) const LOAD_PARSE_POINT_NAME: &[u8] = b"programs.load.parse";

/// Wire spelling for `ProgramsPoint::LoadLower`.
pub(crate) const LOAD_LOWER_POINT_NAME: &[u8] = b"programs.load.lower";

/// Wire spelling for `ProgramsPoint::LoadAssemble`.
pub(crate) const LOAD_ASSEMBLE_POINT_NAME: &[u8] = b"programs.load.assemble";

/// Wire spelling for `ProgramsCount::RowsIn`.
pub(crate) const ROWS_IN_NAME: &[u8] = b"rows_in";

/// Wire spelling for `ProgramsCount::RowsOut`.
pub(crate) const ROWS_OUT_NAME: &[u8] = b"rows_out";

/// Wire spelling for `ProgramsOutcome::Accepted`.
pub(crate) const ACCEPTED_NAME: &[u8] = b"accepted";

/// Wire spelling for `ProgramsOutcome::Refused`.
pub(crate) const REFUSED_NAME: &[u8] = b"refused";

/// Link relation names seeded into every load dictionary.
pub(crate) const LINK_WORDS: [&[u8]; 3] =
    [b"next-token", b"matching-delimiter", b"enclosing-delimiter"];

/// Empty byte spelling used for the ordinary empty word and the reserved absent sentinel.
pub(crate) const EMPTY_BYTES: &[u8] = b"";

/// Diagnostic message used when a rule query is blank or missing before parsing.
pub(crate) const MISSING_QUERY_MESSAGE: &str = "no query";

/// Admission decisions for a written emit.
pub(super) const ADMISSION_POINT: &str = "programs.load.admission";
/// Reverse reachability for one binding slice.
pub(super) const COVERAGE_POINT: &str = "programs.load.coverage";
