//! `query`: curated public facade for query compilation and execution.

pub use client::{Client, LanguageSet, Program};
pub use errors::Error;
pub use namespaces::select;
pub use types::{
    ByteOffset, ByteSpan, Cache, CacheOutcome, CompileErrorDetail, Diagnostic, DiskFile, Field,
    FieldName, FieldNumber, FieldText, FieldValue, FileBytes, FileCount, FileExecutable, FileMeta,
    FilePath, FileReadability, Files, ModulePath, QueryResult, RejectedFile, Report, Rule,
    RuleCount, RuleId, Settings, SourceFile, Span, Stats, StreamItem, StreamReport, Workers,
};
#[cfg(feature = "instrumentation")]
pub use types::{DispatchCount, Instrumented, NodeCount};

pub(crate) mod client;
pub(crate) mod errors;
mod macros;
mod namespaces;
pub(crate) mod types;
