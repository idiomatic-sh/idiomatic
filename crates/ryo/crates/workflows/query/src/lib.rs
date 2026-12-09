#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod application;
pub mod domain;
pub mod inbound;
pub mod outbound;

#[cfg(test)]
pub(crate) mod cases;

pub use application::budget::service::ResidentBudget;
pub use application::pipeline::types::{
    CaseSource, Corpus, NamedQuery, Port, QueryCount, QueryOutcome, QueryPoint, QueryReport,
    QueryRequest, Unread, Unreadable,
};
pub use application::spread::service::SchedulerCrossFileSpread;
pub use domain::admit::types::{
    FlagState, HostCell, HostNumber, HostRelation, HostRow, HostRowNumber, HostText,
    ObservationBinding, ParameterCell, ParameterNumber, ParameterNumbers, ParameterTable,
    ParameterText, ParameterValue, ProducerSelection, QueryApplicability, SourceLanguage,
};
pub use domain::decode::types::{
    Cell, EmittedColumn, EmittedRow, RowKey, RowLimit, SkipReason, Skipped, Slot, TabularRow,
    Unknown,
};
pub use domain::route::types::{RequestHosts, SourceText};
pub use inbound::use_cases::query::errors::QueryError;
pub use inbound::use_cases::rows::errors::RunError;
pub use inbound::use_cases::rows::types::{RunReport, RunRequest};
pub use outbound::cache::errors::CacheError;
pub use outbound::cache::interface::CachePort;
pub use outbound::corpus::errors::CorpusError;
pub use outbound::corpus::interface::CorpusPort;
pub use outbound::corpus::types::{
    ClosedInventory, CorpusFile, CorpusListing, ExecutablePermission, FileSize, ListedNumber,
    PathList, ProjectAuthorityInputs, ReadFailure, RepositorySource, SkippedDirectories,
};
pub use outbound::kept_run::interface::{KeptCall, KeptRunPort};
pub use outbound::kept_run::types::{
    KeptLookup, ScopeChange, ScopeConfiguration, ScopeIndex, ScopeInputs, ScopeLanguage,
};
pub use outbound::load::interface::LoadPort;
pub use outbound::memory::errors::MemoryError;
pub use outbound::memory::interface::MemoryPort;
pub use outbound::memory::types::{BudgetBasisPoints, MemoryBudget, MemoryBytes, MemoryFailure};
pub use outbound::path_globs::errors::PathGlobsError;
pub use outbound::path_globs::interface::PathGlobsPort;
pub use outbound::path_globs::types::{Glob, GlobRefusal, GlobSchema};
pub use outbound::query_headings::errors::HeadingError;
pub use outbound::query_headings::interface::QueryHeadingsPort;
pub use outbound::query_headings::types::{Heading, Message};
pub use outbound::refusal::interface::RefusalPort;
pub use outbound::refusal::types::{Refusal, RefusalMessage};
pub use outbound::scheduler::errors::SchedulerError;
pub use outbound::scheduler::interface::SchedulerPort;
pub use outbound::scheduler::types::{
    JobCount, JobNumber, SchedulerFailure, Spread, WorkerCount, WorkersAsked,
};
pub use outbound::session_report::interface::SessionReportPort;
pub use outbound::session_report::types::RoundTally;
pub use ryo_tree::{Line, LineColumn, Place};
