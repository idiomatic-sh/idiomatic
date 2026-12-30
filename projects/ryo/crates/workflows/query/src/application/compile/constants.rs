//! Compile-time instrumentation point and content-digest domain tags.

/// Closed instrumentation point literal recorded around compilation operations.
pub(crate) const COMPILE_POINT: &str = "query.compile_service";

/// Domain tag partitioning Stage-1 compiled pack fingerprints.
pub(super) const STAGE_ONE_DOMAIN: &[u8] = b"ryo.stage1.fp.v3";

/// Domain tag partitioning 2-stage multi-file compiled pack fingerprints.
pub(super) const MULTI_FILE_DOMAIN: &[u8] = b"ryo.multi.fp.v2";

/// Domain tag partitioning sealed provider contract digests.
pub(super) const PROVIDER_CONTRACT_DOMAIN: &[u8] = b"ryo.provider.contract.v1";
