//! Instrumentation names owned by the coordinate service.
use instrumentation::{PointName, point_literal};
/// File-local work is complete and the same allocation can serve the next file.
pub(super) const NEXT_FILE: PointName = point_literal(b"tree.locate.next_file");
/// First valid offset requires indexing the file's line breaks.
pub(super) const LINE_STARTS: PointName = point_literal(b"tree.locate.line_starts");
