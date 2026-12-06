//! Clocks for a completed interval on the replay thread.
use cpu_time::ThreadTime;
use ryo_measure::PointName;
use std::time::{Duration, Instant};

pub(crate) type PointStart = (PointName, Instant, ThreadTime);

pub(crate) struct Elapsed {
    pub wall: Duration,
    pub cpu: Duration,
}

pub(crate) fn start() -> (Instant, ThreadTime) {
    let cpu = ThreadTime::now();
    (Instant::now(), cpu)
}

pub(crate) fn elapsed((wall, cpu): (Instant, ThreadTime)) -> Elapsed {
    Elapsed {
        wall: wall.elapsed(),
        cpu: cpu.elapsed(),
    }
}
