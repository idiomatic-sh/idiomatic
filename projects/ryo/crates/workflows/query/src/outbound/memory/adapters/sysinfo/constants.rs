//! Diagnostic wording constants for the `sysinfo` memory adapter.

/// Diagnostic message when `sysinfo` refreshes zero process records for the current PID.
pub(super) const REFRESH_EMPTY_MESSAGE: &str = "process memory refresh returned no records";

/// Diagnostic message when the current PID is absent after process refresh.
pub(super) const PROCESS_MISSING_MESSAGE: &str = "current process missing after refresh";
