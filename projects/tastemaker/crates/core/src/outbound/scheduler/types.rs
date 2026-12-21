//! The types of the `scheduler` port: plain data, public fields and derives, with no constructor and no inherent impl.

/// How many workers the invocation's pool runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkerCount(pub usize);

/// The scheduler's Rayon pool, or the error that prevented its construction.
/// Workspace lint uses its thread count to configure Ryo's own workers.
// tastemaker-ignore[idiomatic.arch/port/plain-port-types]: a thread pool has no value to compare: two pools are the same only by identity, so the pool derives no `PartialEq`
#[derive(Clone, Debug)]
pub struct WorkerPool(pub Result<std::sync::Arc<rayon::ThreadPool>, super::errors::SchedulerError>);
