//! Input and report types for canonical file execution.

use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use ryo_operators::direct_match::schema::DirectHit;

/// One source file submitted to the execution engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInput<'a> {
    /// Repository-relative UTF-8 path.
    pub path: NameText<'a>,
    /// Raw file source bytes.
    pub source: ByteSlice<'a>,
}

/// Deduplicated hits emitted for one evaluated file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHits {
    /// Structural hits discovered in this file.
    pub hits: Vec<DirectHit>,
}

/// Closed instrumentation point vocabulary for canonical execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExecutePoint {
    /// Quiet file execution.
    Execute,
    /// Profiled file execution.
    ExecuteProfiled,
    /// Stage-1 summary row extraction.
    ExtractRows,
    /// Single-session ordinary matching and optional Stage-1 extraction.
    ExecuteAndExtract,
}
