//! Application service replay modules for `idiomatic-sh-ryo-query`.

/// Batch execution replay workload.
pub(crate) mod batch;
/// Pack compilation replay workload.
pub(crate) mod compile;
/// Mid-file streaming hit-sink replay workload.
pub(crate) mod stream_sink;
