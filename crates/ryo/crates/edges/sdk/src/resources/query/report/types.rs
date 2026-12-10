//! Public `CheckSessionLineReport` handle and report types for `query report`.

use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::outbound::session_report::factory::CheckSessionLineConnection;

/// Shareable `CHECK_SESSION live` report sink whose clones observe the same bounded round history.
#[derive(Clone, Debug)]
pub struct CheckSessionLineReport<I: Instruments = InstrumentsOff> {
    /// Shared bounded tally buffer connection (kept opaque to callers).
    pub(super) connection: CheckSessionLineConnection,
    /// Measuring kit forwarded to the session-report adapter.
    pub(super) instruments: I,
}
