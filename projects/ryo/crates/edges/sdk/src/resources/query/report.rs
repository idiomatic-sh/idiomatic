//! `query report`: session report sinks and tally vocabulary.
pub use interface::{ReportDelivery, ReportEntryServicePort};
pub use types::{
    RoundTally, SessionFailureReason, SessionLineWriter, SessionReportBytes, TallyDelivery,
};

pub(crate) mod composition;
pub(crate) mod connections;
pub(crate) mod constants;
mod entry;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod composition_test;
#[cfg(test)]
mod entry_test;
