//! Bounded session cache cap and stable measuring-point, count, and outcome literals for the
//! query execution pipeline.

/// Maximum number of admitted rule/schema groups retained in [`super::types::SessionCache`].
pub(crate) const SESSION_CACHE: usize = 64_usize;

/// Measuring point covering one complete `query` batch execution.
pub(super) const POINT_QUERY: &[u8] = b"query.query";
/// Measuring point covering request admission.
pub(super) const POINT_QUERY_ADMIT: &[u8] = b"query.query.admit";
/// Measuring point covering glob compilation.
pub(super) const POINT_QUERY_GLOBS: &[u8] = b"query.query.globs";
/// Measuring point covering kept-run lookup.
pub(super) const POINT_QUERY_KEPT: &[u8] = b"query.query.kept";
/// Measuring point covering missing-group rule loading.
pub(super) const POINT_QUERY_LOAD: &[u8] = b"query.query.load";
/// Measuring point covering file weighting and shard packing.
pub(super) const POINT_QUERY_ROUTE: &[u8] = b"query.query.route";
/// Measuring point covering one worker shard job.
pub(super) const POINT_QUERY_JOB: &[u8] = b"query.query.job";
/// Measuring point covering one cold file read.
pub(super) const POINT_QUERY_READ: &[u8] = b"query.query.read";
/// Measuring point covering the cross-file phase.
pub(super) const POINT_QUERY_CROSS_FILE: &[u8] = b"query.query.cross_file";
/// Measuring point covering kept-run publication.
pub(super) const POINT_QUERY_KEEP: &[u8] = b"query.query.keep";
/// Measuring point covering answer decoding.
pub(super) const POINT_QUERY_DECODE: &[u8] = b"query.query.decode";

/// Count name for input rows/items.
pub(super) const COUNT_ROWS_IN: &[u8] = b"rows_in";
/// Count name for output rows/items.
pub(super) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Outcome recorded once per completed nonempty epoch.
pub(super) const OUTCOME_EPOCH_COMPLETE: &[u8] = b"epoch_complete";
/// Outcome recorded on a cached scope hit.
pub(super) const OUTCOME_FOUND: &[u8] = b"found";
/// Outcome recorded on a cached scope miss.
pub(super) const OUTCOME_MISSING: &[u8] = b"missing";
/// Outcome recorded when an admission or load step refuses a request.
pub(super) const OUTCOME_REFUSED: &[u8] = b"refused";
