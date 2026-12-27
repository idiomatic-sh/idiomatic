//! Checked wire shapes and workflow translations for SDK query resources.

use super::errors::RunError;
use super::multi_types::{
    CompareFinding, CompareHitSpan, ComparisonCompleteness, HostedCell, HostedTable,
    MultiFileRunReport, MultiFileRunRequest, MultiFileStats, RejectedFilePolicy,
};
use super::types::{
    BatchCache, BatchPath, BatchStats, ByteOffset, DiagnosticSpan, DiagnosticStage,
    ExecutionWorkers, FileDiagnostic, FileFindings, FileIndex, HitIdentity, MatchHit, NodeKindCode,
    ProfileRecording, ProfileSummary, RecordedProfile, RejectedFile, RuleIndex, RunReport,
    RunRequest, SourceFile,
};
use ryo_language::Offset;
use ryo_operators::compare::schema::{CompareCell, CompareHit, CompareRow, HitSpan, RelationTable};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::multi_file::{
    ComparisonCompleteness as CoreComparisonCompleteness, MultiFileError, MultiFileReport,
    MultiFileRequest, RejectedFilePolicy as CoreRejectedFilePolicy,
};
use ryo_query::inbound::use_cases::query::types::{
    BatchBytes as CoreBatchBytes, BatchCache as CoreBatchCache, BatchPath as CoreBatchPath,
    DiagnosticStage as CoreDiagnosticStage, ExecutionWorkers as CoreExecutionWorkers,
    FileDiagnostic as CoreFileDiagnostic, FileFindings as CoreFileFindings,
    ProfileRecording as CoreProfileRecording, QueryReport, QueryRequest,
    RecordedProfile as CoreRecordedProfile, RejectedFile as CoreRejectedFile,
    SourceFile as CoreSourceFile,
};
use std::collections::BTreeSet;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Reserved built-in relation name populated from the accepted input file list.
const BUILTIN_FILES_RELATION: &str = "files";

/// Wire shape for caller-supplied single-file / parallel batch execution requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunRequestSchema {
    /// Unchecked caller batch request.
    pub(super) request: RunRequest,
}

/// Refusal emitted when `RunRequestSchema` fails boundary validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum RunRequestSchemaError {
    /// The supplied batch contained no files.
    #[error("query batch is empty")]
    EmptyFiles,
    /// A file entry carried a blank path.
    #[error("source file path is blank")]
    BlankPath,
}

/// Convert an SDK `SourceFile` slice into validated core `SourceFile` entries.
fn convert_source_files(files: Vec<SourceFile>) -> Result<Vec<CoreSourceFile>, RunError> {
    if files.iter().any(|file| file.path.0.trim().is_empty()) {
        return Err(RunError::BlankPath);
    }
    Ok(files
        .into_iter()
        .map(|file| CoreSourceFile {
            path: CoreBatchPath(file.path.0),
            source: CoreBatchBytes(file.source.0),
        })
        .collect())
}

/// Convert an SDK `ProfileRecording` into its workflow equivalent.
const fn to_core_recording(recording: ProfileRecording) -> CoreProfileRecording {
    match recording {
        ProfileRecording::Off => CoreProfileRecording::Off,
        ProfileRecording::On => CoreProfileRecording::On,
    }
}

/// Convert an SDK `ExecutionWorkers` into its workflow equivalent.
pub(crate) const fn to_core_workers(workers: ExecutionWorkers) -> CoreExecutionWorkers {
    match workers {
        ExecutionWorkers::Single => CoreExecutionWorkers::Single,
        ExecutionWorkers::Parallel(count) => CoreExecutionWorkers::Parallel(count),
    }
}

/// Convert an SDK `BatchCache` into its workflow equivalent.
pub(crate) fn to_core_cache(cache: BatchCache) -> CoreBatchCache {
    match cache {
        BatchCache::Off => CoreBatchCache::Off,
        BatchCache::Directory(dir) => CoreBatchCache::Directory(dir),
    }
}

/// Convert an SDK `RejectedFilePolicy` into its workflow equivalent.
const fn to_core_rejected_policy(policy: RejectedFilePolicy) -> CoreRejectedFilePolicy {
    match policy {
        RejectedFilePolicy::ExcludeFromComparison => CoreRejectedFilePolicy::ExcludeFromComparison,
        RejectedFilePolicy::FailComparison => CoreRejectedFilePolicy::FailComparison,
    }
}

impl TryFrom<RunRequestSchema> for QueryRequest {
    type Error = RunRequestSchemaError;

    fn try_from(schema: RunRequestSchema) -> Result<Self, Self::Error> {
        if schema.request.files.is_empty() {
            return Err(RunRequestSchemaError::EmptyFiles);
        }
        if schema
            .request
            .files
            .iter()
            .any(|file| file.path.0.trim().is_empty())
        {
            return Err(RunRequestSchemaError::BlankPath);
        }
        let files = schema
            .request
            .files
            .into_iter()
            .map(|file| CoreSourceFile {
                path: CoreBatchPath(file.path.0),
                source: CoreBatchBytes(file.source.0),
            })
            .collect();
        Ok(Self {
            files,
            recording: to_core_recording(schema.request.recording),
        })
    }
}

/// Decode and validate a wire batch request into a core `QueryRequest`.
pub(super) fn read(request: RunRequest) -> Result<QueryRequest, RunError> {
    QueryRequest::try_from(RunRequestSchema { request }).map_err(|err| match err {
        RunRequestSchemaError::EmptyFiles => RunError::EmptyFiles,
        RunRequestSchemaError::BlankPath => RunError::BlankPath,
    })
}

/// Convert an SDK `HostedCell` into a core `CompareCell`, rejecting invalid span bounds.
fn to_core_cell(cell: HostedCell) -> Result<CompareCell, RunError> {
    match cell {
        HostedCell::Absent => Ok(CompareCell::Absent),
        HostedCell::Text(text) => Ok(CompareCell::Text(Box::from(text.as_str()))),
        HostedCell::Number(num) => Ok(CompareCell::Number(num)),
        HostedCell::File(file) => {
            if file.trim().is_empty() {
                return Err(RunError::HostedSchemaMismatch);
            }
            Ok(CompareCell::File(Box::from(file.as_str())))
        }
        HostedCell::Span { file, start, end } => {
            if file.trim().is_empty() || start.0 > end.0 {
                return Err(RunError::HostedSchemaMismatch);
            }
            Ok(CompareCell::Span {
                file: Box::from(file.as_str()),
                start: Offset::from(start.0),
                end: Offset::from(end.0),
            })
        }
    }
}

/// Convert a core `CompareCell` into an SDK `HostedCell`.
fn from_core_cell(cell: CompareCell) -> HostedCell {
    match cell {
        CompareCell::Absent => HostedCell::Absent,
        CompareCell::Text(text) => HostedCell::Text(String::from(text.as_ref())),
        CompareCell::Number(num) => HostedCell::Number(num),
        CompareCell::File(file) => HostedCell::File(String::from(file.as_ref())),
        CompareCell::Span { file, start, end } => HostedCell::Span {
            file: String::from(file.as_ref()),
            start: ByteOffset(u32::from(start)),
            end: ByteOffset(u32::from(end)),
        },
    }
}

/// Stateful validator checking unique relation names and unique non-blank column names.
struct HostedTableValidator<'a> {
    /// Relation names already seen across the request's hosted tables.
    seen: BTreeSet<&'a str>,
    /// Column names seen within the current hosted table.
    col_names: BTreeSet<&'a str>,
}

impl<'a> HostedTableValidator<'a> {
    /// Construct an empty hosted-table validator.
    const fn new() -> Self {
        Self {
            seen: BTreeSet::new(),
            col_names: BTreeSet::new(),
        }
    }

    /// Validate that every column name in one hosted table is non-blank and unique.
    fn validate_columns(&mut self, columns: &'a [String]) -> Result<(), RunError> {
        self.col_names = BTreeSet::new();
        for col in columns {
            if col.trim().is_empty() || !self.col_names.insert(col.as_str()) {
                return Err(RunError::InvalidHostedRelation);
            }
        }
        Ok(())
    }

    /// Validate all hosted table names and column declarations prior to cell conversion.
    fn validate_all(&mut self, tables: &'a [HostedTable]) -> Result<(), RunError> {
        for table in tables {
            if table.name.trim().is_empty() {
                return Err(RunError::InvalidHostedRelation);
            }
            if table.name == BUILTIN_FILES_RELATION {
                return Err(RunError::ReservedRelationName);
            }
            if !self.seen.insert(table.name.as_str()) {
                return Err(RunError::DuplicateRelationName);
            }
            self.validate_columns(&table.columns)?;
        }
        Ok(())
    }
}

/// Convert one validated SDK `HostedTable` into a core `RelationTable`.
fn convert_hosted_table(table: HostedTable) -> Result<RelationTable, RunError> {
    let col_len = table.columns.len();
    let columns: Box<[Box<str>]> = table
        .columns
        .into_iter()
        .map(|col| Box::from(col.as_str()))
        .collect();
    let rows: Vec<CompareRow> = table
        .rows
        .into_iter()
        .map(|row| {
            if row.cells.len() != col_len {
                return Err(RunError::InvalidHostedRelation);
            }
            let cells: Box<[CompareCell]> = row
                .cells
                .into_iter()
                .map(to_core_cell)
                .collect::<Result<Box<[_]>, _>>()?;
            Ok(CompareRow { cells })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(RelationTable {
        name: Box::from(table.name.as_str()),
        columns,
        rows,
    })
}

/// Validate and convert an SDK `MultiFileRunRequest` into a core `MultiFileRequest`.
pub(super) fn read_multi_file(request: MultiFileRunRequest) -> Result<MultiFileRequest, RunError> {
    if request.files.is_empty() && request.hosted_tables.is_empty() {
        return Err(RunError::EmptyFiles);
    }
    let files = convert_source_files(request.files)?;
    HostedTableValidator::new().validate_all(&request.hosted_tables)?;
    let hosted_tables: Vec<RelationTable> = request
        .hosted_tables
        .into_iter()
        .map(convert_hosted_table)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(MultiFileRequest {
        files,
        hosted_tables,
        recording: to_core_recording(request.recording),
        rejected_policy: to_core_rejected_policy(request.rejected_policy),
    })
}

/// Convert workflow `FileFindings` into SDK-owned `FileFindings`.
fn from_core_findings(files: Vec<CoreFileFindings>) -> Vec<FileFindings> {
    files
        .into_iter()
        .map(|entry| FileFindings {
            file_index: FileIndex(entry.file_index.0),
            hits: entry
                .hits
                .into_iter()
                .map(|hit| MatchHit {
                    rule: RuleIndex(hit.rule.0),
                    id: HitIdentity {
                        start: ByteOffset(u32::from(hit.id.start)),
                        end: ByteOffset(u32::from(hit.id.end)),
                        kind: NodeKindCode(u16::from(hit.id.kind)),
                    },
                    start: ByteOffset(u32::from(hit.start)),
                    end: ByteOffset(u32::from(hit.end)),
                })
                .collect(),
        })
        .collect()
}

/// Convert workflow `ByteSpan` diagnostics into SDK-owned `DiagnosticSpan`s.
fn from_core_spans(spans: Vec<ryo_language::ByteSpan>) -> Vec<DiagnosticSpan> {
    spans
        .into_iter()
        .map(|span| DiagnosticSpan {
            start: ByteOffset(u32::from(span.start)),
            end: ByteOffset(u32::from(span.end)),
        })
        .collect()
}

/// Convert workflow `RejectedFile` entries into SDK-owned `RejectedFile` entries.
fn from_core_rejected(rejected: Vec<CoreRejectedFile>) -> Vec<RejectedFile> {
    rejected
        .into_iter()
        .map(|entry| RejectedFile {
            file_index: FileIndex(entry.file_index.0),
            path: BatchPath(entry.path.0),
            diagnostics: from_core_spans(entry.diagnostics),
        })
        .collect()
}

/// Convert workflow `FileDiagnostic` entries into SDK-owned `FileDiagnostic` entries.
fn from_core_diagnostics(diagnostics: Vec<CoreFileDiagnostic>) -> Vec<FileDiagnostic> {
    diagnostics
        .into_iter()
        .map(|entry| FileDiagnostic {
            file_index: FileIndex(entry.file_index.0),
            path: BatchPath(entry.path.0),
            stage: match entry.stage {
                CoreDiagnosticStage::StageOne => DiagnosticStage::StageOne,
            },
            spans: from_core_spans(entry.spans),
        })
        .collect()
}

/// Convert workflow `RecordedProfile` into an SDK-owned `RecordedProfile`.
fn from_core_profile(profile: CoreRecordedProfile) -> RecordedProfile {
    match profile {
        CoreRecordedProfile::Off => RecordedProfile::Off,
        CoreRecordedProfile::Recorded(prof) => RecordedProfile::Recorded(ProfileSummary {
            files_seen: prof.files_seen.0,
            files_screened_out: prof.files_screened_out.0,
            files_parsed: prof.files_parsed.0,
            nodes_visited: prof.nodes_visited.0,
            anchor_dispatches: prof.anchor_dispatches.0,
            structural_hits: prof.structural_hits.0,
            emitted_hits: prof.emitted_hits.0,
        }),
    }
}

/// Convert a core `CompareHit` into an SDK-owned `CompareFinding`.
fn from_core_compare_hit(hit: CompareHit) -> CompareFinding {
    let span = match hit.span {
        HitSpan::FileOnly => CompareHitSpan::FileOnly,
        HitSpan::Range(range) => CompareHitSpan::Range {
            start: ByteOffset(u32::from(range.start)),
            end: ByteOffset(u32::from(range.end)),
        },
    };
    let cells = hit
        .cells
        .into_vec()
        .into_iter()
        .map(|(key, val)| (String::from(key.as_ref()), from_core_cell(val)))
        .collect();
    CompareFinding {
        rule: RuleIndex(hit.rule.0),
        file: String::from(hit.file.as_ref()),
        span,
        cells,
    }
}

/// Convert workflow `ComparisonCompleteness` into SDK-owned `ComparisonCompleteness`.
const fn from_core_completeness(
    completeness: CoreComparisonCompleteness,
) -> ComparisonCompleteness {
    match completeness {
        CoreComparisonCompleteness::Complete => ComparisonCompleteness::Complete,
        CoreComparisonCompleteness::PartialExcludedRejected { excluded_files } => {
            ComparisonCompleteness::PartialExcludedRejected { excluded_files }
        }
    }
}

/// Translate a workflow `QueryReport` into an SDK-owned `RunReport`.
pub(super) fn write_report(report: QueryReport) -> RunReport {
    RunReport {
        files: from_core_findings(report.files),
        rejected_files: from_core_rejected(report.rejected_files),
        diagnostics: from_core_diagnostics(report.diagnostics),
        stats: BatchStats {
            files_executed: report.stats.files_executed,
            files_from_cache: report.stats.files_from_cache,
            files_rejected: report.stats.files_rejected,
        },
        profile: from_core_profile(report.profile),
    }
}

/// Translate a workflow `MultiFileReport` into an SDK-owned `MultiFileRunReport`.
pub(super) fn write_multi_report(report: MultiFileReport) -> MultiFileRunReport {
    MultiFileRunReport {
        files: from_core_findings(report.files),
        rejected_files: from_core_rejected(report.rejected_files),
        diagnostics: from_core_diagnostics(report.diagnostics),
        compare_hits: report
            .compare_hits
            .into_iter()
            .map(from_core_compare_hit)
            .collect(),
        completeness: from_core_completeness(report.completeness),
        stats: MultiFileStats {
            files_executed: report.stats.files_executed,
            files_extracted: report.stats.files_extracted,
            files_rejected: report.stats.files_rejected,
            rows_extracted: report.stats.rows_extracted,
            compare_clauses_executed: report.stats.compare_clauses_executed,
        },
        profile: from_core_profile(report.profile),
    }
}

/// Translate a workflow `QueryError` into an SDK-owned `RunError`.
pub(super) fn map_query_error(err: QueryError) -> RunError {
    match err {
        QueryError::EmptyFiles => RunError::EmptyFiles,
        QueryError::Walk(walk_err) => RunError::Walk(walk_err.to_string()),
        QueryError::Cache(cache_err) => RunError::Cache(cache_err.to_string()),
        QueryError::WorkerPanicked => RunError::WorkerPanicked,
    }
}

/// Translate a workflow `MultiFileError` into an SDK-owned `RunError`.
pub(super) fn map_multi_error(err: MultiFileError) -> RunError {
    match err {
        MultiFileError::Query(query_err) => map_query_error(query_err),
        MultiFileError::Compare(cmp_err) => RunError::Compare(cmp_err.to_string()),
        MultiFileError::ReservedRelationName => RunError::ReservedRelationName,
        MultiFileError::DuplicateRelationName => RunError::DuplicateRelationName,
        MultiFileError::InvalidHostedRelation => RunError::InvalidHostedRelation,
        MultiFileError::HostedSchemaMismatch => RunError::HostedSchemaMismatch,
        MultiFileError::IncompleteStageOne => RunError::IncompleteStageOne,
        MultiFileError::DuplicateFilePath => RunError::DuplicateFilePath,
    }
}
