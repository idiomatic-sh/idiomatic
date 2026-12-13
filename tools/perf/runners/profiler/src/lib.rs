//! Attach a recorder to a Ryo workload and keep its unmodified application result.
#[cfg(test)]
mod profile_test;
pub mod timing;
#[cfg(test)]
mod timing_test;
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
