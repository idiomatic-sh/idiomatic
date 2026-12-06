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

/// The number of rows consumed at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsIn(u64);

impl From<u64> for RowsIn {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<RowsIn> for u64 {
    fn from(value: RowsIn) -> Self {
        value.0
    }
}

/// The number of rows produced at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsOut(u64);

impl From<u64> for RowsOut {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<RowsOut> for u64 {
    fn from(value: RowsOut) -> Self {
        value.0
    }
}

/// The zero-sized start returned when measurement is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// The bytes of a point or outcome literal before UTF-8 validation.
pub(super) type MeasurementNameBytes<const N: usize> = [u8; N];

/// Validated, borrowed UTF-8 spelling shared by point and outcome names.
pub(super) type StaticNameText = &'static str;

/// Wrap validated storage in the opaque measurement point.
pub(super) const fn wrap_point(text: StaticNameText) -> PointName {
    PointName(text)
}

/// Wrap validated storage in the opaque outcome name.
pub(super) const fn wrap_outcome(text: StaticNameText) -> OutcomeName {
    OutcomeName(text)
}
