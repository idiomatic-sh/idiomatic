//! Clocks for a completed interval on the replay thread.
use cpu_time::ThreadTime;
use std::time::{Duration, Instant};

/// Wall and CPU durations from the same replay thread.
#[derive(Clone, Copy, Debug)]
pub struct Elapsed {
    /// Elapsed monotonic time.
    pub wall: Duration,
    /// CPU consumed by the calling thread.
    pub cpu: Duration,
}

/// Marks recorded at the start of one measured interval.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SampleClock {
    /// Starting monotonic clock reading.
    pub wall: Instant,
    /// Starting CPU reading for the current thread.
    pub cpu: ThreadTime,
}

/// Start a paired wall and thread CPU sample.
pub(crate) fn start() -> SampleClock {
    let cpu = ThreadTime::now();
    SampleClock {
        wall: Instant::now(),
        cpu,
    }
}

/// Finish both readings before any verification or formatting.
pub(crate) fn elapsed(start: &SampleClock) -> Elapsed {
    Elapsed {
        wall: start.wall.elapsed(),
        cpu: start.cpu.elapsed(),
    }
}

/// A completed operation together with the measurements from its calling thread.
#[derive(Debug)]
pub struct Timed<T> {
    /// Application result, including any error the workload returned.
    pub output: T,
    /// Wall and thread CPU measured before returning the output.
    pub elapsed: Elapsed,
}

/// Measure one completed workload on the current thread.
/// Other threads contribute to elapsed wall time, while CPU belongs to this thread.
pub fn sample<T>(operation: impl FnOnce() -> T) -> Timed<T> {
    let clock = start();
    let output = operation();
    Timed {
        output,
        elapsed: elapsed(&clock),
    }
}
