//! SDK-owned multi-file query compilation, hosted-relation, request, and report data contracts.

use super::stream_types::QueryModule;
use super::types::{
    BatchPath, ByteOffset, FileDiagnostic, FileFindings, ProfileRecording, RecordedProfile,
    RejectedFile, RuleIndex, SourceFile,
};

/// Cell value type declared in a [`HostedColumnSchema`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostedCellType {
    /// UTF-8 string value.
    Text,
    /// Signed 64-bit integer value.
    Number,
    /// Repository-relative logical file path.
    File,
    /// File-qualified byte span.
    Span,
}

/// Whether a hosted relation column permits [`HostedCell::Absent`] values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostedColumnNullability {
    /// Every row must provide a non-absent cell of the declared [`HostedCellType`].
    NonNull,
    /// Rows may supply [`HostedCell::Absent`] in addition to the declared [`HostedCellType`].
    Nullable,
}

/// One column declaration inside a [`HostedRelationSchema`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedColumnSchema {
    /// Column name.
    pub name: String,
    /// Declared value type for this column.
    pub cell_type: HostedCellType,
    /// Whether [`HostedCell::Absent`] is permitted in this column.
    pub nullability: HostedColumnNullability,
}

impl HostedColumnSchema {
    /// Construct a non-null hosted column schema.
    #[must_use]
    pub fn non_null(name: impl Into<String>, cell_type: HostedCellType) -> Self {
        Self {
            name: name.into(),
            cell_type,
            nullability: HostedColumnNullability::NonNull,
        }
    }

    /// Construct a nullable hosted column schema.
    #[must_use]
    pub fn nullable(name: impl Into<String>, cell_type: HostedCellType) -> Self {
        Self {
            name: name.into(),
            cell_type,
            nullability: HostedColumnNullability::Nullable,
        }
    }
}

/// Schema of one caller-hosted relation referenced during multi-file query compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedRelationSchema {
    /// Relation name (must not be blank or the reserved built-in `files`).
    pub name: String,
    /// Ordered column schemas.
    pub columns: Vec<HostedColumnSchema>,
}

/// One typed cell stored in a [`HostedTable`] row or emitted in a [`CompareFinding`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostedCell {
    /// Missing / undefined scalar value.
    Absent,
    /// UTF-8 string value.
    Text(String),
    /// Signed 64-bit integer value.
    Number(i64),
    /// Repository-relative logical file path.
    File(String),
    /// File-qualified byte span.
    Span {
        /// Repository-relative logical file path.
        file: String,
        /// Inclusive UTF-8 start byte offset.
        start: ByteOffset,
        /// Exclusive UTF-8 end byte offset.
        end: ByteOffset,
    },
}

/// One typed row inside a [`HostedTable`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedRow {
    /// Positional cells aligned with [`HostedTable::columns`].
    pub cells: Vec<HostedCell>,
}

/// Caller-supplied relation table visible to Stage-2 `compare` clauses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostedTable {
    /// Relation name (must not be blank or the reserved built-in `files`).
    pub name: String,
    /// Ordered column names.
    pub columns: Vec<String>,
    /// Rows belonging to this hosted relation.
    pub rows: Vec<HostedRow>,
}

/// Static parameter value supplied when compiling a parameterized multi-file RyoQL query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryParamValue {
    /// Scalar UTF-8 string parameter.
    Text(String),
    /// Scalar signed 64-bit integer parameter.
    Number(i64),
    /// Ordered list of UTF-8 string parameters.
    TextList(Vec<String>),
    /// Ordered list of signed 64-bit integer parameters.
    NumberList(Vec<i64>),
}

/// One named parameter binding supplied to [`MultiFileQuerySpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryParamBinding {
    /// Parameter name without leading sigil.
    pub name: String,
    /// Typed parameter value.
    pub value: QueryParamValue,
}

/// One rule inside a fused multi-rule 2-stage [`MultiFilePackSpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileRuleSpec {
    /// Canonical rule identifier.
    pub name: String,
    /// Exact RyoQL source text (`match`, `extract`, and/or `compare` clauses).
    pub source: String,
    /// Static parameter bindings substituted before lowering this rule.
    pub params: Vec<QueryParamBinding>,
}

/// Fused multi-rule 2-stage pack specification compiled against a [`super::types::BoundProvider`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFilePackSpec {
    /// Ordered rules lowered and compiled into one fused Stage-1 + Stage-2 executable.
    pub rules: Vec<MultiFileRuleSpec>,
    /// Shared RyoQL fragment modules imported by rules in this pack.
    pub modules: Vec<QueryModule>,
    /// Schemas of any caller-hosted tables referenced by Stage-2 `compare` clauses.
    pub hosted_schemas: Vec<HostedRelationSchema>,
}

/// Metadata for an additional corpus file exposed in the built-in `files` table without Stage-1 parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusFileMeta {
    /// Repository-relative UTF-8 path of the file.
    pub path: BatchPath,
    /// Logical line count using the canonical Stage-1 line-start definition.
    pub lines: u64,
    /// Exact source byte length.
    pub bytes: usize,
}

/// SDK-owned specification used to validate and compile a multi-file RyoQL query against a [`super::types::BoundProvider`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileQuerySpec {
    /// Complete RyoQL query source text (`match`, `extract`, and/or `compare` clauses).
    pub source: String,
    /// Schemas of any caller-hosted tables referenced by Stage-2 `compare` clauses.
    pub hosted_schemas: Vec<HostedRelationSchema>,
    /// Static parameter bindings substituted before lowering.
    pub params: Vec<QueryParamBinding>,
}

/// Summary produced by [`super::compile::validate_multi_file_query`] after full planning and physical compilation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedQuerySummary {
    /// Number of Stage-1 ordinary `match` clauses.
    pub match_clauses: usize,
    /// Number of Stage-1 `extract` clauses.
    pub extract_clauses: usize,
    /// Number of Stage-2 `compare` clauses.
    pub compare_clauses: usize,
    /// Ordered names of relations produced by Stage-1 extraction.
    pub extracted_relations: Vec<String>,
}

/// Explicit Stage-2 comparison policy when one or more Stage-1 files were syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RejectedFilePolicy {
    /// Exclude syntax-rejected files from the built-in `files` table so missing extracted rows
    /// can never trigger false negative Stage-2 matches.
    ExcludeFromComparison,
    /// Fail Stage-2 comparison with [`super::errors::RunError::IncompleteStageOne`] if any input
    /// file was syntax-rejected in Stage 1.
    FailComparison,
}

/// Explicit completeness status of Stage-1 inputs supplied to Stage-2 comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComparisonCompleteness {
    /// Every input file was accepted in Stage 1.
    Complete,
    /// One or more syntax-rejected files were excluded from `files` and extracted relations.
    PartialExcludedRejected {
        /// Number of syntax-rejected files excluded from Stage-2 comparison inputs.
        excluded_files: usize,
    },
}

/// Optional byte span attached to a [`CompareFinding`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CompareHitSpan {
    /// Finding applies to the entire file without a byte range.
    FileOnly,
    /// Finding targets a specific byte range within [`CompareFinding::file`].
    Range {
        /// Inclusive UTF-8 start byte offset.
        start: ByteOffset,
        /// Exclusive UTF-8 end byte offset.
        end: ByteOffset,
    },
}

/// One deterministically ordered cross-file finding emitted by Stage-2 comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompareFinding {
    /// Zero-based rule ordinal inside the compiled program.
    pub rule: RuleIndex,
    /// Repository-relative logical file path.
    pub file: String,
    /// Optional byte span within `file`.
    pub span: CompareHitSpan,
    /// Deterministic structured key-value payload cells emitted by the rule.
    pub cells: Vec<(String, HostedCell)>,
}

/// Honest accounting counters for 2-stage multi-file execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiFileStats {
    /// Files evaluated by Stage-1 rule matching.
    pub files_executed: usize,
    /// Files evaluated by Stage-1 row extraction.
    pub files_extracted: usize,
    /// Files rejected by the language parser.
    pub files_rejected: usize,
    /// Total Stage-1 summary rows extracted across accepted files.
    pub rows_extracted: usize,
    /// Number of Stage-2 comparison clauses evaluated.
    pub compare_clauses_executed: usize,
}

/// SDK multi-file execution request carrying source files, optional hosted tables, and rejection policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileRunRequest {
    /// Ordered repository source files to evaluate in Stage 1.
    pub files: Vec<SourceFile>,
    /// Caller-supplied hosted relation tables visible to Stage-2 `compare` clauses.
    pub hosted_tables: Vec<HostedTable>,
    /// Whether to record granular Stage-1 execution counters.
    pub recording: ProfileRecording,
    /// Policy governing Stage-2 comparison when any Stage-1 file is syntax-rejected.
    pub rejected_policy: RejectedFilePolicy,
}

/// SDK multi-file execution report carrying Stage-1 findings, rejections, diagnostics, completeness, and Stage-2 hits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileRunReport {
    /// Stage-1 single-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Stage-1 parser-rejected files in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Diagnostics collected per file and execution stage in deterministic input order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Stage-2 deterministically sorted and deduplicated cross-file findings.
    pub compare_hits: Vec<CompareFinding>,
    /// Explicit completeness status of Stage-1 data supplied to Stage-2 comparison.
    pub completeness: ComparisonCompleteness,
    /// Honest accounting of Stage-1 matching, extraction, rejections, and Stage-2 clauses.
    pub stats: MultiFileStats,
    /// Optional aggregated Stage-1 execution profile.
    pub profile: RecordedProfile,
}
