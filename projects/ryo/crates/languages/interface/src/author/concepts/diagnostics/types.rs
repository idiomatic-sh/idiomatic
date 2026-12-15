//! Retained diagnostic columns and syntax-completeness classification.

use ryo_table::table::types::Offset;
use ryo_tree::tree_read::types::{DiagnosticCode, DiagnosticPhase, TreeImpact};

/// Whether a file's syntax or lexical stream remained complete.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntaxCompleteness {
    /// No diagnostic compromised completeness.
    #[default]
    Complete,
    /// At least one diagnostic indicates missing or recovered syntax.
    Incomplete,
}

/// Concatenated UTF-8 buffer storing retained diagnostic messages.
#[derive(Debug, Default)]
pub(crate) struct DiagnosticBuffer(pub String);

/// Columnar parser diagnostics retained across files in `Elements`.
#[derive(Debug, Default)]
pub(crate) struct Diagnostics {
    /// Concatenated UTF-8 diagnostic messages.
    pub text: DiagnosticBuffer,
    /// Starting byte offset of each message in `text`.
    pub from: Vec<Offset>,
    /// Exclusive ending byte offset of each message in `text`.
    pub to: Vec<Offset>,
    /// Starting source byte offset of each diagnostic.
    pub start: Vec<Offset>,
    /// Exclusive ending source byte offset of each diagnostic.
    pub end: Vec<Offset>,
    /// Stable provider code of each diagnostic.
    pub code: Vec<DiagnosticCode>,
    /// Producer stage of each diagnostic.
    pub phase: Vec<DiagnosticPhase>,
    /// Tree impact of each diagnostic.
    pub impact: Vec<TreeImpact>,
}
