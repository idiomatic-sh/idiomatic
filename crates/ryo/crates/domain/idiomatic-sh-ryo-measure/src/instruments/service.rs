//! Measurement name validation and the default adapter.

use super::constants::EMPTY_NAME;
use super::interface::Instruments;
use super::types::{OutcomeName, PointName, RowsIn, RowsOut, Unmeasured};

/// The zero-sized measurement adapter.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstrumentsService;

pub use InstrumentsService as InstrumentsOff;

impl InstrumentsService {
    /// Constructs an adapter that discards every observation.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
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

impl PointName {
    /// Constructs a name from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if the bytes are invalid UTF-8.
    #[must_use]
    pub const fn literal<const N: usize>(bytes: &'static [u8; N]) -> Self {
        Self(name_literal(bytes))
    }
}

impl OutcomeName {
    /// Constructs a name from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if the bytes are invalid UTF-8.
    #[must_use]
    pub const fn literal<const N: usize>(bytes: &'static [u8; N]) -> Self {
        Self(name_literal(bytes))
    }
}

/// Decodes a static measurement name in const contexts.
const fn name_literal(bytes: &'static [u8]) -> &'static str {
    let (name, valid) = match str::from_utf8(bytes) {
        Ok(name) => (name, true),
        Err(_) => (EMPTY_NAME, false),
    };
    assert!(valid, "measurement names must be UTF-8");
    name
}
