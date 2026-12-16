//! How much of a failed tool's output is kept.

/// The lines of output a failure keeps.
pub const TAIL_LINES: usize = 20;
/// The most bytes of output a failure tail keeps, from its end.
pub const TAIL_BYTES: usize = 8192;
/// Label for the first stream of a mixed diagnostic.
pub const STDERR_HEADER: &str = "[stderr]";
/// Label for the second stream of a mixed diagnostic.
pub const STDOUT_HEADER: &str = "[stdout]";
/// The lines of failure body text kept per failing test case.
pub const TEST_DETAIL_LINES: usize = 8;
/// The most bytes of failure body text kept per failing test case, from its end.
pub const TEST_DETAIL_BYTES: usize = 1024;
/// What joins the lines kept.
pub const NEWLINE: &str = "\n";
/// The word a violation the lock accepts is said with, and the name of the records an operation accepts.
pub const ACCEPTED: &str = "accepted";
/// The word a record some of whose violations no longer occur is said with.
pub const RESOLVED: &str = "resolved";
/// Why a tool's output that is empty is no report: no log, no measurement.
pub const NOTHING: &str = "the tool printed nothing";
