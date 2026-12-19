//! Instruments for caller-defined points, outcomes and logical counts.
//!
//! ```
//! use instrumentation::{Instruments, MeasurementCount, Off, count_literal, point_literal};
//!
//! let start = Off.enter(point_literal(b"scanner.walk"));
//! let count = MeasurementCount { name: count_literal(b"files_scanned"), value: 3.into() };
//! Off.leave(start, &[count]);
//! ```
mod interface;
#[cfg(feature = "recording")]
pub mod recording;
mod service;
mod types;

pub use interface::{Instruments, PullPoint};
pub use service::Off;
pub use types::{
    CountAmount, CountName, MeasurementCount, OutcomeName, PointName, Unmeasured, count_literal,
    outcome_literal, point_literal,
};
