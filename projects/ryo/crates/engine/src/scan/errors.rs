//! Error, refusal, and provider-fault types for per-file scanning.
use super::constants::{
    FAULT_FILE_NOT_VISITED, FAULT_NODE_OTHER_FILE, FAULT_NODE_OUTSIDE_TABLE,
    FAULT_SPAN_OUTSIDE_FILE,
};
use core::fmt::{Display, Formatter, Result as FmtResult};
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::errors::WalkError;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_table::table::errors::TableError;
use thiserror::Error;

/// Human-readable cause for a partial or refused relation read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PartialCause(String);

impl From<String> for PartialCause {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<PartialCause> for String {
    #[inline]
    fn from(value: PartialCause) -> Self {
        value.0
    }
}

impl AsRef<str> for PartialCause {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for PartialCause {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Extent or ownership invariant violated by a language provider's filled relation cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProviderFault {
    /// A `file` column contained a file identifier other than the visited file.
    FileNotVisited,
    /// A `Node` cell carried a file identifier other than the visited file.
    NodeOfAnotherFile,
    /// A `Node` cell position lay outside the file's syntax tree element table.
    NodeOutsideTable,
    /// A `Span` cell had reversed bounds or an end offset past the file's byte length.
    SpanOutsideFile,
}

impl Display for ProviderFault {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::FileNotVisited => f.write_str(FAULT_FILE_NOT_VISITED),
            Self::NodeOfAnotherFile => f.write_str(FAULT_NODE_OTHER_FILE),
            Self::NodeOutsideTable => f.write_str(FAULT_NODE_OUTSIDE_TABLE),
            Self::SpanOutsideFile => f.write_str(FAULT_SPAN_OUTSIDE_FILE),
        }
    }
}

/// Reason a rule binding was refused during owner bind preparation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BindingRefusal(String);

impl From<String> for BindingRefusal {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<BindingRefusal> for String {
    #[inline]
    fn from(value: BindingRefusal) -> Self {
        value.0
    }
}

impl AsRef<str> for BindingRefusal {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for BindingRefusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Diagnostic explaining why a project table read failed for a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProjectRefusal(String);

impl From<String> for ProjectRefusal {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<ProjectRefusal> for String {
    #[inline]
    fn from(value: ProjectRefusal) -> Self {
        value.0
    }
}

impl AsRef<str> for ProjectRefusal {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for ProjectRefusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Per-rule refusal produced while filling, evaluating, or publishing one file's rule.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum FileRefusal {
    /// Evaluation exceeded the configured work or memory budget.
    #[error("evaluation exceeded work budget")]
    OverBudget,
    /// A lazy fill failed mid-evaluation, invalidating dependent rule answers.
    #[error("lazy relation fill did not complete")]
    IncompleteFill,
    /// An operator step faulted during evaluation.
    #[error("operator fault: {0}")]
    Operator(#[from] OperatorFault),
    /// Row publication could not convert a candidate cell into an answer value.
    #[error("answer conversion failed: {}", .0.as_ref())]
    Answer(ToolMessage),
    /// A relation fill wrote a malformed column width or row length.
    #[error("relation `{}` fill error: {error}", relation.as_ref())]
    Fill {
        /// Catalog or named relation spelling.
        relation: RelationName,
        /// Table writer validation error.
        error: TableError,
    },
    /// A language provider violated file, node, or span extent invariants.
    #[error("provider `{}` violated extent on `{}`: {fault}", language.as_ref(), relation.as_ref())]
    Provider {
        /// Producing language name.
        language: LanguageName,
        /// Catalog or named relation spelling.
        relation: RelationName,
        /// Specific extent invariant violated.
        fault: ProviderFault,
    },
    /// A relation supplier failed or returned an unexpected result count.
    #[error("relation `{}` unavailable: {cause}", relation.as_ref())]
    Relation {
        /// Catalog or named relation spelling.
        relation: RelationName,
        /// Diagnostic cause from the supplier.
        cause: PartialCause,
    },
    /// The binding could not run because owner binding refused it.
    #[error("binding refused: {0}")]
    Unbound(BindingRefusal),
    /// Project tables reported a refusal for the file.
    #[error("project table refusal: {0}")]
    Project(ProjectRefusal),
    /// Low-level table storage error during packing or answer writing.
    #[error("table error: {0}")]
    Table(#[from] TableError),
}

/// File-level scan error aborting the current file while preserving accumulated counters.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ScanError {
    /// The language reader returned without delivering exactly one numbered file.
    #[error("language reader did not deliver the requested file")]
    NotDelivered,
    /// The language reader reported a walk failure.
    #[error("language walk failed: {0}")]
    Walk(#[from] WalkError),
    /// Populating a live project layout failed for this file.
    #[error("project tables failed for file: {0}")]
    ProjectTablesServicePort(FileRefusal),
}
