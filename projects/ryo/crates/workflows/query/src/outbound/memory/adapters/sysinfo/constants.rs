//! Diagnostic wording constants for the `sysinfo` memory adapter.

/// Diagnostic message when `sysinfo` refreshes zero process records for the current PID.
pub(super) const REFRESH_EMPTY_MESSAGE: &str = "process memory refresh returned no records";

/// Diagnostic message when the current PID is absent after process refresh.
pub(super) const PROCESS_MISSING_MESSAGE: &str = "current process missing after refresh";

/// Kernel link naming the caller in the PID namespace of the mounted procfs.
#[cfg(target_os = "linux")]
pub(super) const PROC_SELF: &str = "/proc/self";
