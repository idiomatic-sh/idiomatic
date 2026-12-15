#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod application;
pub mod domain;
pub mod inbound;
pub mod outbound;

#[cfg(test)]
pub(crate) mod cases;

pub use crate::outbound::path_globs::types::{
    Glob, GlobPathOrdinal, GlobRefusal, GlobSchema, SortedPaths,
};
pub use application::budget::service::ResidentBudget;
pub use application::pipeline::types::{
    CaseSource, Corpus, CorpusQueryRequest as QueryRequest, NamedQuery, Port, QueryCount,
    QueryOutcome, QueryPoint, QueryReport, Unread, Unreadable,
};
pub use application::spread::service::SchedulerCrossFileSpread;
pub use domain::admit::types::{
    FlagState, HostCell, HostNumber, HostRelation, HostRow, HostRowNumber, HostText,
    ObservationBinding, ParameterCell, ParameterNumber, ParameterNumbers, ParameterTable,
    ParameterText, ParameterValue, ProducerSelection, QueryApplicability, SourceLanguage,
};
pub use domain::decode::types::{
    Cell, CellNode, CellNumber, CellSymbol, EmittedColumn, EmittedRow, NodeFile, RowKey, RowLimit,
    SkipDetail, SkipReason, Skipped, Slot, TabularRow, Unknown, UnknownExplanation,
};
pub use domain::route::types::{RequestHosts, SourceText};
pub use inbound::use_cases::query::errors::QueryError;
pub use inbound::use_cases::query::use_case::{QueryEnv, QueryPorts};
pub use inbound::use_cases::rows::errors::RowsError;
pub use inbound::use_cases::rows::types::{RunReport, RunRequest};
pub use inbound::use_cases::rows::use_case::{RowsEnv, RowsPorts};
pub use outbound::cache::errors::CacheError;
pub use outbound::cache::interface::CacheOutboundPort;
pub use outbound::cache::types::ScopeIndex;
pub use outbound::corpus::errors::CorpusError;
pub use outbound::corpus::interface::CorpusOutboundPort;
pub use outbound::corpus::types::{
    ClosedInventory, CorpusFile, CorpusListing, FileExecutable as ExecutablePermission, FileSize,
    ListedNumber, PathList, ProjectAuthorityInputs, ReadFailure, RepositorySource,
    SkippedDirectories,
};
pub use outbound::load::interface::LoadOutboundPort;
pub use outbound::memory::errors::MemoryError;
pub use outbound::memory::interface::MemoryOutboundPort;
pub use outbound::memory::types::{BudgetBasisPoints, MemoryBudget, MemoryBytes, MemoryFailure};
pub use outbound::path_globs::errors::PathGlobsError;
pub use outbound::path_globs::interface::PathGlobsOutboundPort;
pub use outbound::query_headings::errors::QueryHeadingsError;
pub use outbound::query_headings::interface::QueryHeadingsOutboundPort;
pub use outbound::query_headings::types::{Heading, Message};
pub use outbound::refusal::interface::RefusalOutboundPort;
pub use outbound::refusal::types::{Refusal, RefusalText};
pub use outbound::scheduler::errors::SchedulerError;
pub use outbound::scheduler::interface::SchedulerOutboundPort;
pub use outbound::scheduler::types::{
    JobCount, JobNumber, SchedulerFailure, Spread, WorkerCount, WorkersAsked,
};
pub use outbound::session_report::interface::SessionReportOutboundPort;
pub use outbound::session_report::types::{RoundTally, SessionFailureReason};
pub use ryo_tree::{Line, LineColumn, Place};
