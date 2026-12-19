//! Constants for answer decoding and tabular row projection.

/// Default maximum row count kept by `rows` when the caller uses [`super::types::RowLimit::default`].
pub(crate) const DEFAULT_ROW_LIMIT: usize = 20_usize;

/// Raw sentinel word indicating a null cell in `StoredRead` answer tables.
pub(crate) const NULL_CELL_WORD: u64 = u64::MAX;

/// Heading inserted as the leading column when projecting rows from multiple queries.
pub(crate) const RULE_HEADING: &str = "rule";

/// Trailing heading reporting the one-based line number of an emitted row.
pub(crate) const LINE_HEADING: &str = "line";

/// Trailing heading reporting the one-based column number of an emitted row.
pub(crate) const COLUMN_HEADING: &str = "column";

/// Project the emitted rows onto their union of headings.
pub(super) const POINT_PROJECT_ROWS: &[u8] = b"query.project_rows";

/// Decode file and closed answers for one slot.
pub(super) const POINT_DECODE_SLOT_ANSWERS: &[u8] = b"query.decode_slot_answers";
