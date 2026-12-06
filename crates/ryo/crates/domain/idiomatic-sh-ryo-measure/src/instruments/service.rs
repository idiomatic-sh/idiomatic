//! Measurement name validation and the default adapter.

use super::constants::EMPTY_NAME;
use super::interface::Instruments;
use super::types::{
    MeasurementNameBytes, OutcomeName, PointName, RowsIn, RowsOut, StaticNameText, Unmeasured,
    wrap_outcome, wrap_point,
};

/// The zero-sized measurement adapter.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstrumentsService;

/// Constructs an adapter that discards every observation.
///
/// # Examples
///
/// ```
/// use ryo_measure::instruments::service::{off, point_literal};
/// use ryo_measure::{Instruments, PointName, RowsIn, RowsOut};
///
/// const SELECT: PointName = point_literal(b"example.select");
/// let instruments = off();
/// let start = instruments.enter(SELECT);
/// let values = [2, 3, 8];
/// let selected = values.into_iter().filter(|value| *value > 2).count();
/// instruments.leave(start, RowsIn::from(3), RowsOut::from(u64::try_from(selected).unwrap()));
/// ```
#[must_use = "pass the returned adapter to the operation to disable its measurements"]
pub const fn off() -> InstrumentsService {
    InstrumentsService
}

impl Instruments for InstrumentsService {
    type Start = Unmeasured;

    #[inline]
    fn enter(&self, _point: PointName) -> Self::Start {
        Unmeasured
    }

    #[inline]
    fn leave(&self, _start: Self::Start, _rows_in: RowsIn, _rows_out: RowsOut) {}

    #[inline]
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Constructs a name from a static UTF-8 byte literal.
///
/// # Panics
///
/// Panics if the bytes are invalid UTF-8.
#[must_use = "pass the point name to the instrumentation call that records it"]
pub const fn point_literal<const N: usize>(bytes: &'static MeasurementNameBytes<N>) -> PointName {
    wrap_point(name_literal(bytes))
}

/// Constructs a name from a static UTF-8 byte literal.
///
/// # Panics
///
/// Panics if the bytes are invalid UTF-8.
#[must_use = "pass the outcome name to the instrumentation call that records it"]
pub const fn outcome_literal<const N: usize>(
    bytes: &'static MeasurementNameBytes<N>,
) -> OutcomeName {
    wrap_outcome(name_literal(bytes))
}

/// Decodes a static measurement name in const contexts.
const fn name_literal<const N: usize>(bytes: &'static MeasurementNameBytes<N>) -> StaticNameText {
    let (name, valid) = match str::from_utf8(bytes) {
        Ok(name) => (name, true),
        Err(_) => (EMPTY_NAME, false),
    };
    assert!(valid, "measurement names must be UTF-8");
    name
}
