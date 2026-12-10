//! The words a stamp names how a run is read with.

/// A SARIF run.
pub const SARIF: &[u8] = b"sarif";
/// A Bencher Metric Format run.
pub const BMF: &[u8] = b"bmf";
/// The revision git reads an end of a range left out as.
pub const HEAD: &str = "HEAD";
/// The digest of a file that is absent.
pub const ABSENT: &str = "absent";
/// How long after a file's modification its record stays racy: a record taken sooner may have missed a write in the
/// same timestamp tick, the coarsest of which, on the filesystems asymptote runs on, is two seconds.
pub const RACY: super::types::Moment = super::types::Moment(2_000_000_000);
