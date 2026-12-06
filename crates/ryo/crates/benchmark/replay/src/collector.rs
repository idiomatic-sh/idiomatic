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

/// Start a paired wall and thread CPU sample.
pub(crate) fn start() -> (Instant, ThreadTime) {
    let cpu = ThreadTime::now();
    (Instant::now(), cpu)
}

/// Finish both readings before any verification or formatting.
pub(crate) fn elapsed((wall, cpu): (Instant, ThreadTime)) -> Elapsed {
    Elapsed {
        wall: wall.elapsed(),
        cpu: cpu.elapsed(),
    }
}
