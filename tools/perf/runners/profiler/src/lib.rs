//! Attach a recorder to a Ryo workload and keep its unmodified application result.
#[cfg(test)]
mod profile_test;
use exclusive::{ExclusiveError, ExclusiveProfiler, Snapshot as ExclusiveSnapshot};
use instrumentation::recording::{Recorder, RecordingError, Snapshot};
use ryo_replay::{Elapsed, sample};

/// Output and observation scopes of one completed program invocation.
#[derive(Debug)]
pub struct Profile<T> {
    /// Value produced by the application, including any application-level failure.
    pub output: T,
    /// Logical point calls, counters and outcomes attributed to the thread that reported them.
    pub observations: Snapshot,
    /// Wall time of the invocation and CPU time of the calling thread.
    pub elapsed: Elapsed,
}

/// Supply one shared recorder at the application's composition root.
///
/// The workload must finish its worker threads before returning. Collection, validation and
/// formatting happen after the measured application call.
///
/// # Errors
///
/// Propagates malformed, overflowing or still-open observations from the recorder.
pub fn profile<T>(workload: impl FnOnce(&Recorder) -> T) -> Result<Profile<T>, RecordingError> {
    let recorder = Recorder::default();
    let completion = sample(|| workload(&recorder));
    Ok(Profile {
        output: completion.output,
        observations: recorder.snapshot()?,
        elapsed: completion.elapsed,
    })
}

/// Output and exclusive span measurements from one workload.
#[derive(Debug)]
pub struct ExclusiveProfile<T> {
    /// Unmodified application result.
    pub output: T,
    /// Per-point and stage self time summed over worker threads.
    pub observations: ExclusiveSnapshot,
    /// Elapsed wall time and calling thread CPU time of the invocation.
    pub elapsed: Elapsed,
}

/// Profile a workload that joins its workers before returning.
///
/// # Errors
/// Returns an error if the workload leaves open or abandoned spans.
pub fn profile_exclusive<T>(
    workload: impl FnOnce(&ExclusiveProfiler) -> T,
) -> Result<ExclusiveProfile<T>, ExclusiveError> {
    let profiler = ExclusiveProfiler::default();
    let completion = sample(|| workload(&profiler));
    Ok(ExclusiveProfile {
        output: completion.output,
        observations: profiler.snapshot()?,
        elapsed: completion.elapsed,
    })
}
