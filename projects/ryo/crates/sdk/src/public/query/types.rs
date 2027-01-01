//! Passive consumer data contracts for unified single-language and multi-language query execution.

use ryo_plan::select::types::Query;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;

/// Detailed compile-time failure message preserving exact rule attribution and planner/compiler fault details.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileErrorDetail(pub(crate) Box<str>);

impl Display for CompileErrorDetail {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// Stable, self-describing rule identifier stamped onto every emitted [`QueryResult`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleId(pub Arc<str>);

impl From<&str> for RuleId {
    fn from(value: &str) -> Self {
        Self(Arc::from(value))
    }
}

impl From<String> for RuleId {
    fn from(value: String) -> Self {
        Self(Arc::from(value.as_str()))
    }
}

/// One typed fluent [`Query`] rule compiled into a runnable program.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rule {
    /// Stable rule identifier stamped onto every emitted result.
    pub id: RuleId,
    /// Typed single-file or cross-file query (`Selector`, `GlobScope`, `CountSelector`, `CrossSelector` convert via `From`).
    pub query: Query,
}

/// Content-addressed warm cache storage configuration for batch query execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cache {
    /// Execute without reading or writing cached per-file results.
    Off,
    /// Persist packed binary cache files inside this directory keyed by derived program digest.
    ///
    /// Single-provider single-file programs read and write per-file cache entries
    /// (`Stats.cache == CacheOutcome::Created | Loaded`); multi-provider and cross-file/projected
    /// unified programs currently execute uncached (`Stats.cache == CacheOutcome::Disabled`).
    Directory(PathBuf),
}

/// Outcome of warm-cache initialization for one query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CacheOutcome {
    /// Warm caching was disabled or not used for this execution.
    Disabled,
    /// Warm caching was enabled and created a new cache file on disk (cold run).
    Created,
    /// Warm caching loaded and verified an existing cache file from disk (warm run).
    Loaded,
}

/// Worker concurrency for batch query execution (`1` = single-threaded, `> 1` = parallel work-stealing).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Workers(pub NonZeroUsize);

/// Passive client settings supplied once to `ryo::factory::new`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Worker count (`1` = single-threaded, `> 1` = parallel).
    pub workers: Workers,
    /// Content-addressed warm cache storage configuration.
    pub cache: Cache,
}

/// UTF-8 byte offset within a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(pub u32);

impl From<u32> for ByteOffset {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

/// Half-open UTF-8 byte range within a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteSpan {
    /// Inclusive UTF-8 start byte offset.
    pub start: ByteOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: ByteOffset,
}

/// Repository-relative UTF-8 file path for a batch source entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(pub Arc<str>);

impl From<&str> for FilePath {
    fn from(value: &str) -> Self {
        Self(Arc::from(value))
    }
}

impl From<String> for FilePath {
    fn from(value: String) -> Self {
        Self(Arc::from(value.as_str()))
    }
}

impl From<Arc<str>> for FilePath {
    fn from(value: Arc<str>) -> Self {
        Self(value)
    }
}

/// Raw source bytes for one batch source entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileBytes(pub Vec<u8>);

impl From<Vec<u8>> for FileBytes {
    fn from(value: Vec<u8>) -> Self {
        Self(value)
    }
}

impl From<&[u8]> for FileBytes {
    fn from(value: &[u8]) -> Self {
        Self(value.to_vec())
    }
}

/// Per-file record for one syntax-rejected file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectedFile {
    /// Repository-relative UTF-8 file path.
    pub path: FilePath,
    /// Collected syntax error byte spans for this file.
    pub spans: Vec<ByteSpan>,
}

/// Host executable permission status for a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileExecutable {
    /// Non-executable regular file.
    Standard,
    /// File carries executable permission bits.
    Executable,
}

/// Host readability status for a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileReadability {
    /// File bytes were readable.
    Readable,
    /// File could not be read due to host permissions.
    Unreadable,
}

/// Logical module path assigned to a source file (empty when none).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModulePath(pub Arc<str>);

impl From<&str> for ModulePath {
    fn from(value: &str) -> Self {
        Self(Arc::from(value))
    }
}

impl From<String> for ModulePath {
    fn from(value: String) -> Self {
        Self(Arc::from(value.as_str()))
    }
}

impl From<Arc<str>> for ModulePath {
    fn from(value: Arc<str>) -> Self {
        Self(value)
    }
}

/// Passive host metadata carried alongside an in-memory [`SourceFile`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileMeta {
    /// Host executable permission status.
    pub executable: FileExecutable,
    /// Host readability status.
    pub readable: FileReadability,
    /// Logical module path (empty when absent).
    pub module: ModulePath,
}

impl From<FileExecutable> for FileMeta {
    fn from(executable: FileExecutable) -> Self {
        Self {
            executable,
            readable: FileReadability::Readable,
            module: ModulePath(Arc::from(String::new())),
        }
    }
}

impl From<FileReadability> for FileMeta {
    fn from(readable: FileReadability) -> Self {
        Self {
            executable: FileExecutable::Standard,
            readable,
            module: ModulePath(Arc::from(String::new())),
        }
    }
}

impl From<ModulePath> for FileMeta {
    fn from(module: ModulePath) -> Self {
        Self {
            executable: FileExecutable::Standard,
            readable: FileReadability::Readable,
            module,
        }
    }
}

/// One in-memory source file submitted to [`Files::Memory`] or [`Files::Disk`]'s `overrides`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Repository-relative UTF-8 file path.
    pub path: FilePath,
    /// Raw file source bytes.
    pub bytes: FileBytes,
    /// Host file metadata (`executable`, `readable`, `module`).
    pub meta: FileMeta,
}

impl From<(FilePath, FileBytes)> for SourceFile {
    fn from((path, bytes): (FilePath, FileBytes)) -> Self {
        Self {
            path,
            bytes,
            meta: FileMeta {
                executable: FileExecutable::Standard,
                readable: FileReadability::Readable,
                module: ModulePath(Arc::from(String::new())),
            },
        }
    }
}

impl From<(&str, &[u8])> for SourceFile {
    fn from((path, bytes): (&str, &[u8])) -> Self {
        Self {
            path: FilePath::from(path),
            bytes: FileBytes::from(bytes),
            meta: FileMeta {
                executable: FileExecutable::Standard,
                readable: FileReadability::Readable,
                module: ModulePath(Arc::from(String::new())),
            },
        }
    }
}

impl From<(&str, Vec<u8>)> for SourceFile {
    fn from((path, bytes): (&str, Vec<u8>)) -> Self {
        Self {
            path: FilePath::from(path),
            bytes: FileBytes::from(bytes),
            meta: FileMeta {
                executable: FileExecutable::Standard,
                readable: FileReadability::Readable,
                module: ModulePath(Arc::from(String::new())),
            },
        }
    }
}

impl From<(String, Vec<u8>)> for SourceFile {
    fn from((path, bytes): (String, Vec<u8>)) -> Self {
        Self {
            path: FilePath::from(path),
            bytes: FileBytes::from(bytes),
            meta: FileMeta {
                executable: FileExecutable::Standard,
                readable: FileReadability::Readable,
                module: ModulePath(Arc::from(String::new())),
            },
        }
    }
}

/// One on-disk file entry submitted to [`Files::Disk`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiskFile {
    /// Repository-relative UTF-8 file path.
    pub path: FilePath,
    /// Optional logical module path (empty when absent).
    pub module: ModulePath,
}

impl From<FilePath> for DiskFile {
    fn from(path: FilePath) -> Self {
        Self {
            path,
            module: ModulePath(Arc::from(String::new())),
        }
    }
}

impl From<&str> for DiskFile {
    fn from(path: &str) -> Self {
        Self {
            path: FilePath::from(path),
            module: ModulePath(Arc::from(String::new())),
        }
    }
}

impl From<String> for DiskFile {
    fn from(path: String) -> Self {
        Self {
            path: FilePath::from(path),
            module: ModulePath(Arc::from(String::new())),
        }
    }
}

impl From<(FilePath, ModulePath)> for DiskFile {
    fn from((path, module): (FilePath, ModulePath)) -> Self {
        Self { path, module }
    }
}

/// Source-file input batch evaluated by `Program::query`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Files {
    /// In-memory files (tests, small tools, IDE buffers) executed with zero disk I/O.
    Memory(Vec<SourceFile>),
    /// On-disk files loaded lazily on demand inside the engine's bounded-RAM budget.
    Disk {
        /// Base directory joined with each entry's relative path.
        root: PathBuf,
        /// Ordered repository-relative disk file entries with optional logical module paths.
        files: Vec<DiskFile>,
        /// In-memory overrides replacing or supplementing disk entries for incremental evaluation.
        overrides: Vec<SourceFile>,
    },
}

/// Field name emitted in a structured [`QueryResult`] payload.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldName(pub String);

impl From<&str> for FieldName {
    fn from(value: &str) -> Self {
        Self(String::from(value))
    }
}

impl From<String> for FieldName {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// UTF-8 scalar text value emitted inside a [`FieldValue`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldText(pub String);

impl From<&str> for FieldText {
    fn from(value: &str) -> Self {
        Self(String::from(value))
    }
}

impl From<String> for FieldText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// Signed 64-bit scalar integer value emitted inside a [`FieldValue`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldNumber(pub i64);

impl From<i64> for FieldNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

/// Typed scalar value emitted in a [`Field`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldValue {
    /// Missing / undefined scalar value.
    Absent,
    /// UTF-8 string value.
    Text(FieldText),
    /// Signed 64-bit integer value.
    Number(FieldNumber),
    /// Repository-relative logical file path.
    File(FilePath),
    /// File-qualified byte span.
    Span {
        /// Repository-relative logical file path.
        file: FilePath,
        /// Byte range within `file`.
        span: ByteSpan,
    },
}

/// Byte span attached to a [`QueryResult`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Span {
    /// Result applies to the entire file without a byte range.
    File,
    /// Result targets a specific byte range within [`QueryResult::file`].
    Range(ByteSpan),
}

/// One named structured payload field emitted on a [`QueryResult`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Field {
    /// Field key emitted by the rule.
    pub name: FieldName,
    /// Typed field value.
    pub value: FieldValue,
}

/// One deterministically ordered single-file, cross-file, or field-bearing result.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryResult {
    /// Stable rule identifier that emitted this result.
    pub rule: RuleId,
    /// Repository-relative logical file path.
    pub file: FilePath,
    /// Byte span within `file`, or whole-file anchor.
    pub span: Span,
    /// Deterministic structured key-value payload fields emitted by the rule.
    pub fields: Vec<Field>,
}

/// One syntax diagnostic span emitted by a language parser.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Diagnostic {
    /// Repository-relative UTF-8 file path.
    pub file: FilePath,
    /// UTF-8 byte range of the syntax diagnostic within `file`.
    pub span: ByteSpan,
}

/// Count of files accounted for in [`Stats`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileCount(pub usize);

impl From<usize> for FileCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

/// Count of compiled rules inside an executed program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleCount(pub usize);

impl From<usize> for RuleCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

/// Count of syntax nodes visited across live-evaluated files (requires the `instrumentation` feature).
#[cfg(feature = "instrumentation")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeCount(pub usize);

#[cfg(feature = "instrumentation")]
impl From<usize> for NodeCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

/// Count of clause anchor dispatches executed across live-evaluated files (requires the `instrumentation` feature).
#[cfg(feature = "instrumentation")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DispatchCount(pub usize);

#[cfg(feature = "instrumentation")]
impl From<usize> for DispatchCount {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

/// Honest per-batch file evaluation accounting returned inside [`Report`] and [`StreamReport`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stats {
    /// Files evaluated live during this call (includes screened-out and syntax-rejected files).
    pub files_evaluated: FileCount,
    /// Files satisfied directly from the warm cache without live parsing or matching.
    pub files_replayed: FileCount,
    /// Deterministically sorted repository-relative paths of files evaluated live in this call.
    pub evaluated_files: Vec<FilePath>,
    /// Deterministically sorted repository-relative paths of files replayed from warm cache in this call.
    pub replayed_files: Vec<FilePath>,
    /// Deterministically sorted repository-relative paths of files reported as unreadable.
    pub unreadable_files: Vec<FilePath>,
    /// Warm-cache initialization outcome for this execution.
    pub cache: CacheOutcome,
    /// Total number of rules compiled into the executed program.
    pub rules_compiled: RuleCount,
    /// Total syntax nodes visited across live-evaluated files (requires the `instrumentation` feature).
    #[cfg(feature = "instrumentation")]
    pub nodes_visited: NodeCount,
    /// Total clause anchor dispatches across live-evaluated files (requires the `instrumentation` feature).
    #[cfg(feature = "instrumentation")]
    pub anchor_dispatches: DispatchCount,
}

/// Unified batch report returned by `Program::query` for both memory and disk inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// Single-file, cross-file, and field-bearing query results in engine publication order.
    pub results: Vec<QueryResult>,
    /// Deterministically sorted records for every syntax-rejected file.
    pub rejected_files: Vec<RejectedFile>,
    /// Deterministically sorted syntax diagnostic spans across both accepted and rejected files.
    pub diagnostics: Vec<Diagnostic>,
    /// Honest accounting of live-evaluated, warm-cache-replayed, and unreadable files.
    pub stats: Stats,
}

/// Summary report returned at the end of `Program::query_stream`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamReport {
    /// Deterministically sorted records for every syntax-rejected file.
    pub rejected_files: Vec<RejectedFile>,
    /// Deterministically sorted syntax diagnostic spans across both accepted and rejected files.
    pub diagnostics: Vec<Diagnostic>,
    /// Honest accounting of live-evaluated, warm-cache-replayed, and unreadable files.
    pub stats: Stats,
}

/// One item yielded by `Program::query_stream`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamItem {
    /// One finalized query result emitted in engine publication order.
    Result(QueryResult),
    /// Terminal batch summary emitted once after all results have been yielded.
    Done(StreamReport),
}

/// Language provider set paired with caller-supplied instrumentation (requires the `instrumentation` feature).
#[cfg(feature = "instrumentation")]
#[derive(Clone, Copy, Debug)]
pub struct Instrumented<L, I> {
    /// Wrapped single provider, `ryo::languages![...]` group, or homogeneous slice.
    pub languages: L,
    /// Instrumentation kit forwarded into the execution engine and operators.
    pub instruments: I,
}
