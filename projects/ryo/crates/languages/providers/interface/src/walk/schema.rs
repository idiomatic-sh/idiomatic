//! Pure schema marker paired with `walk::schema_test` provider-contract test groups.

/// Static suite label identifying one grouped provider-contract test module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WalkSuiteLabel(pub(super) &'static str);
