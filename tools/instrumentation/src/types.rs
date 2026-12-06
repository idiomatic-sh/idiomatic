//! Values exchanged with measurement adapters.

/// The static name a service assigns to a measurement point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PointName(&'static str);

impl From<&'static str> for PointName {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}

impl From<PointName> for &'static str {
    fn from(value: PointName) -> Self {
        value.0
    }
}

/// The static name a service assigns to an outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutcomeName(&'static str);

impl From<&'static str> for OutcomeName {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}

impl From<OutcomeName> for &'static str {
    fn from(value: OutcomeName) -> Self {
        value.0
    }
}

/// The static name a caller assigns to a logical counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountName(&'static str);

impl From<&'static str> for CountName {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}

impl From<CountName> for &'static str {
    fn from(value: CountName) -> Self {
        value.0
    }
}

/// Full-width nonnegative quantity reported by a counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountAmount(u64);

impl From<u64> for CountAmount {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<CountAmount> for u64 {
    fn from(value: CountAmount) -> Self {
        value.0
    }
}

/// One tool-defined observation supplied when closing a span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeasurementCount {
    /// Caller-owned name specifying what was counted.
    pub name: CountName,
    /// Amount observed during this call, including zero.
    pub value: CountAmount,
}

/// The zero-sized start returned when measurement is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// Construct a point name from static UTF-8 bytes.
///
/// # Panics
///
/// Panics for invalid UTF-8.
#[must_use = "use the name when entering a point"]
#[inline]
pub const fn point_literal(bytes: &'static [u8]) -> PointName {
    PointName(name(bytes))
}

/// Construct an outcome name from static UTF-8 bytes.
///
/// # Panics
///
/// Panics for invalid UTF-8.
#[must_use = "use the name when recording an outcome"]
#[inline]
pub const fn outcome_literal(bytes: &'static [u8]) -> OutcomeName {
    OutcomeName(name(bytes))
}

/// Construct a counter name from static UTF-8 bytes.
///
/// # Panics
///
/// Panics for invalid UTF-8.
#[must_use = "associate the counter with its observed amount"]
#[inline]
pub const fn count_literal(bytes: &'static [u8]) -> CountName {
    CountName(name(bytes))
}

const fn name(bytes: &'static [u8]) -> &'static str {
    match str::from_utf8(bytes) {
        Ok(value) => value,
        Err(_) => panic!("instrumentation names must be valid UTF-8"),
    }
}
