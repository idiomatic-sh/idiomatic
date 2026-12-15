//! `query report`: session report sinks and tally vocabulary.

pub(crate) mod composition;
pub(crate) mod connections;
pub(crate) mod constants;
pub(crate) mod entry;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod entry_test;

pub use ryo_query::RoundTally;
pub use ryo_query::SessionReportOutboundPort;

pub use entry::{
    check_session_line, check_session_line_with, node_counters_event, node_counters_event_with, off,
};
pub use types::{CheckSessionLineReport, NodeCountersEventReport, OffReport};
