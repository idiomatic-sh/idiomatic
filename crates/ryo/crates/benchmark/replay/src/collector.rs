//! Clocks for a completed interval on the replay thread.
use cpu_time::ThreadTime;
use ryo_measure::PointName;
use std::time::{Duration, Instant};

/// Point identity and clock marks carried by the recording adapter.
pub(crate) type PointStart = (PointName, Instant, ThreadTime);

/// Wall and CPU durations from the same replay thread.
pub(crate) struct Elapsed {
    /// Elapsed monotonic time.
    pub wall: Duration,
    /// CPU consumed by the calling thread.
    pub cpu: Duration,
}

/// Marks recorded at the start of one measured interval.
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
