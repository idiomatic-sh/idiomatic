//! Test support for the `session_report` outbound port: its shared contract and in-memory fake.

pub(crate) mod contract;
#[path = "../../../tests/support/session_report/fixtures.rs"]
pub(crate) mod events;
pub(crate) mod fake;
