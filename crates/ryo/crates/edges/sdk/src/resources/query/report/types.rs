//! Public `CheckSessionLineReport` handle and report types for `query report`.

use instrumentation::Instruments;

/// Shareable `CHECK_SESSION live` report sink whose clones observe the same bounded round history.
#[derive(Clone, Debug)]
pub struct CheckSessionLineReport<C, I: Instruments> {
    /// Shared bounded tally buffer connection.
    pub(super) connection: C,
    /// Measuring kit forwarded to the session-report adapter.
    pub(super) instruments: I,
}
