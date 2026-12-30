//! Checked wire shapes and workflow translations for SDK query resources.

use super::errors::RunError;
use super::types::{
    BatchPath, BatchStats, BuiltMultiQueryPackSpec, BuiltQueryPackSpec, ByteOffset,
    CacheLoadOutcome, CompareCellEntry, CompareFinding, CompareHitSpan, ComparisonCompleteness,
    CompiledMultiFileQuery, CompiledQuery, DiagnosticSpan, DiagnosticStage, FileDiagnostic,
    FileFindings, FileIndex, HitIdentity, HostedCell, HostedCellType, HostedColumnNullability,
    HostedRelationSpec, HostedTable, MatchHit, MultiFilePackSpec, MultiFileRunReport,
    MultiFileRunRequest, MultiFileStats, NodeKindCode, ProfileRecording, ProfileSummary,
    ProgramFingerprintDigest, QueryPackSpec, QueryParamValue, RecordedProfile, RejectedFile,
    RejectedFilePolicy, RuleIndex, RunReport, RunRequest, SdkCellNumber, SdkCellText,
    SdkClauseCount, SdkColumnName, SdkDispatchCount, SdkExtractedRows, SdkFileCount, SdkHitCount,
    SdkNodeCount, SdkRuleCount, SdkSyntaxKindName, StreamRunReport, StreamRunRequest,
};
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes as CoreBatchBytes, BatchPath as CoreBatchPath, BuiltMultiRuleEntry, BuiltRuleEntry,
    ByteLength as CoreByteLength, CacheLoadOutcome as CoreCacheLoadOutcome,
    ColumnNullability as CoreColumnNullability,
    ComparisonCompleteness as CoreComparisonCompleteness, CompileMultiRequest, CompilePackRequest,
    CompiledMultiPack, CompiledPack, CorpusByteCount as CoreCorpusByteCount,
    CorpusFileMeta as CoreCorpusFileMeta, CorpusLineCount as CoreCorpusLineCount,
    DescriptorSetting, DiagnosticStage as CoreDiagnosticStage, ExpectedHostedColumn,
    ExpectedHostedSchema, FileDiagnostic as CoreFileDiagnostic, FileFindings as CoreFileFindings,
    FileIndex as CoreFileIndex, HostedColumnName as CoreHostedColumnName,
    HostedRelationName as CoreHostedRelationName, MultiFileReport, MultiFileRequest,
    MultiRuleSourceEntry, ProfileRecording as CoreProfileRecording, QueryReport, QueryRequest,
    RecordedProfile as CoreRecordedProfile, RejectedFile as CoreRejectedFile,
    RejectedFilePolicy as CoreRejectedFilePolicy, RuleName as CoreRuleName, RuleSourceEntry,
    RuleSourceText as CoreRuleSourceText, SettingKeyName, SettingValueText,
    SourceFile as CoreSourceFile, StreamFileEntry as CoreStreamFileEntry, StreamQueryReport,
    StreamQueryRequest,
};
use ryo_language::{ByteSpan, Integer, Offset};
use ryo_operators::compare::schema::{CompareCell, CompareHit, CompareRow, HitSpan, RelationSet};
use ryo_operators::direct_match::schema::DirectHit;
use ryo_plan::compare_plan::types::{CompareCellType, ParamValue, ParameterBindings};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Reserved built-in relation name populated from the accepted input file list.
const BUILTIN_FILES_RELATION: &str = "files";

/// Borrowed name key stored in wire validation sets.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct NameKeySchema<'a>(&'a str);

/// Owned name key stored in wire validation sets.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct OwnedNameKeySchema(Box<str>);

/// Wire shape for caller-supplied single-file batch execution requests.
#[derive(Clone, Debug)]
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

/// Convert an SDK `ProfileRecording` into its workflow equivalent.
const fn to_core_recording(recording: ProfileRecording) -> CoreProfileRecording {
    match recording {
        ProfileRecording::Off => CoreProfileRecording::Off,
        ProfileRecording::On => CoreProfileRecording::On,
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
            program: schema.request.program.compiled_pack,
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

/// Validate and convert an SDK `QueryPackSpec` into a core `CompilePackRequest`.
pub(super) fn read_compile_pack(spec: QueryPackSpec) -> Result<CompilePackRequest, RunError> {
    if spec.pack_rules.is_empty() {
        return Err(RunError::InvalidSpec);
    }
    let mut rules = Vec::with_capacity(spec.pack_rules.len());
    for rule in spec.pack_rules {
        if rule.rule_name.0.trim().is_empty() || rule.rule_source.0.trim().is_empty() {
            return Err(RunError::InvalidSpec);
        }
        rules.push(RuleSourceEntry {
            name: CoreRuleName(Box::from(rule.rule_name.0.as_str())),
            source: CoreRuleSourceText(Box::from(rule.rule_source.0.as_str())),
        });
    }
    let settings = spec
        .pack_settings
        .into_iter()
        .map(|s| DescriptorSetting {
            key: SettingKeyName(Box::from(s.setting_key.0.as_str())),
            value: SettingValueText(Box::from(s.setting_value.0.as_str())),
        })
        .collect();
    Ok(CompilePackRequest::FromSources { rules, settings })
}

/// Validate and convert an SDK `BuiltQueryPackSpec` into a core `CompilePackRequest`.
pub(super) fn read_compile_built_pack(
    spec: BuiltQueryPackSpec,
) -> Result<CompilePackRequest, RunError> {
    if spec.pack_rules.is_empty() {
        return Err(RunError::InvalidSpec);
    }
    let mut rules = Vec::with_capacity(spec.pack_rules.len());
    for rule in spec.pack_rules {
        if rule.rule_name.0.trim().is_empty() {
            return Err(RunError::InvalidSpec);
        }
        rules.push(BuiltRuleEntry {
            name: CoreRuleName(Box::from(rule.rule_name.0.as_str())),
            spec: rule.query,
        });
    }
    let settings = spec
        .pack_settings
        .into_iter()
        .map(|s| DescriptorSetting {
            key: SettingKeyName(Box::from(s.setting_key.0.as_str())),
            value: SettingValueText(Box::from(s.setting_value.0.as_str())),
        })
        .collect();
    Ok(CompilePackRequest::FromBuilt { rules, settings })
}

/// Validate and convert hosted relation specifications into core `ExpectedHostedSchema`s.
fn to_core_hosted_specs(
    specs: Vec<HostedRelationSpec>,
) -> Result<Vec<ExpectedHostedSchema>, RunError> {
    let mut seen_rels: BTreeSet<OwnedNameKeySchema> = BTreeSet::new();
    specs
        .into_iter()
        .map(|spec| {
            let name = spec.rel_name.0.trim();
            if name.is_empty() {
                return Err(RunError::InvalidHostedRelation);
            }
            if name == BUILTIN_FILES_RELATION {
                return Err(RunError::ReservedRelationName);
            }
            if !seen_rels.insert(OwnedNameKeySchema(Box::from(name))) {
                return Err(RunError::DuplicateRelationName);
            }
            let mut seen_cols: BTreeSet<NameKeySchema<'_>> = BTreeSet::new();
            let columns: Box<[ExpectedHostedColumn]> = spec
                .rel_columns
                .iter()
                .map(|col| {
                    if col.col_name.0.trim().is_empty()
                        || !seen_cols.insert(NameKeySchema(col.col_name.0.as_str()))
                    {
                        return Err(RunError::InvalidHostedRelation);
                    }
                    Ok(ExpectedHostedColumn {
                        name: CoreHostedColumnName(Box::from(col.col_name.0.as_str())),
                        cell_type: match col.cell_type {
                            HostedCellType::Text => CompareCellType::Text,
                            HostedCellType::Number => CompareCellType::Number,
                            HostedCellType::File => CompareCellType::File,
                            HostedCellType::Span => CompareCellType::Span,
                        },
                        nullability: match col.nullability {
                            HostedColumnNullability::NonNull => CoreColumnNullability::NonNull,
                            HostedColumnNullability::Nullable => CoreColumnNullability::Nullable,
                        },
                    })
                })
                .collect::<Result<Box<[_]>, _>>()?;
            Ok(ExpectedHostedSchema {
                name: CoreHostedRelationName(Box::from(spec.rel_name.0.as_str())),
                columns,
            })
        })
        .collect()
}

/// Validate and convert an SDK `MultiFilePackSpec` into a core `CompileMultiRequest`.
pub(super) fn read_compile_multi(spec: MultiFilePackSpec) -> Result<CompileMultiRequest, RunError> {
    if spec.multi_rules.is_empty() {
        return Err(RunError::InvalidSpec);
    }
    let expected_hosted_schemas = to_core_hosted_specs(spec.hosted_specs)?;
    let rules = spec
        .multi_rules
        .into_iter()
        .map(|rule| {
            if rule.multi_rule_name.0.trim().is_empty()
                || rule.multi_rule_source.0.trim().is_empty()
            {
                return Err(RunError::InvalidSpec);
            }
            let mut entries = BTreeMap::new();
            for binding in rule.multi_rule_params {
                if binding.param_name.0.trim().is_empty() {
                    return Err(RunError::InvalidSpec);
                }
                let val = match binding.param_value {
                    QueryParamValue::Text(t) => ParamValue::Text(WordText::from(t.0.as_str())),
                    QueryParamValue::Number(n) => ParamValue::Number(Integer::from(n.0)),
                    QueryParamValue::TextList(list) => ParamValue::TextList(
                        list.into_iter()
                            .map(|t| WordText::from(t.0.as_str()))
                            .collect(),
                    ),
                    QueryParamValue::NumberList(list) => ParamValue::NumberList(
                        list.into_iter().map(|n| Integer::from(n.0)).collect(),
                    ),
                };
                drop(entries.insert(WordText::from(binding.param_name.0.as_str()), val));
            }
            Ok(MultiRuleSourceEntry {
                name: CoreRuleName(Box::from(rule.multi_rule_name.0.as_str())),
                source: CoreRuleSourceText(Box::from(rule.multi_rule_source.0.as_str())),
                bindings: ParameterBindings(entries),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(CompileMultiRequest::FromSources {
        rules,
        expected_hosted_schemas,
    })
}

/// Validate and convert an SDK `BuiltMultiQueryPackSpec` into a core `CompileMultiRequest`.
pub(super) fn read_compile_built_multi(
    spec: BuiltMultiQueryPackSpec,
) -> Result<CompileMultiRequest, RunError> {
    if spec.multi_rules.is_empty() {
        return Err(RunError::InvalidSpec);
    }
    let expected_hosted_schemas = to_core_hosted_specs(spec.hosted_specs)?;
    let mut rules = Vec::with_capacity(spec.multi_rules.len());
    for rule in spec.multi_rules {
        if rule.multi_rule_name.0.trim().is_empty() {
            return Err(RunError::InvalidSpec);
        }
        rules.push(BuiltMultiRuleEntry {
            name: CoreRuleName(Box::from(rule.multi_rule_name.0.as_str())),
            spec: rule.multi_query,
        });
    }
    Ok(CompileMultiRequest::FromBuilt {
        rules,
        expected_hosted_schemas,
    })
}

/// Convert a core `CompiledPack` into an SDK-owned `CompiledQuery`.
pub(super) fn write_compiled_query(pack: CompiledPack) -> CompiledQuery {
    let compiled_fingerprint = ProgramFingerprintDigest(pack.fingerprint().0);
    let compiled_rule_count = SdkRuleCount(pack.domain().rule_count.0);
    let compiled_kind_names = pack
        .kind_names()
        .iter()
        .map(|k| SdkSyntaxKindName(k.0.clone()))
        .collect();
    let compiled_profile = pack.program().profile.clone();
    CompiledQuery {
        compiled_pack: pack,
        compiled_fingerprint,
        compiled_rule_count,
        compiled_kind_names,
        compiled_profile,
    }
}

/// Convert a core `CompiledMultiPack` into an SDK-owned `CompiledMultiFileQuery`.
pub(super) const fn write_compiled_multi(pack: CompiledMultiPack) -> CompiledMultiFileQuery {
    let multi_fingerprint = ProgramFingerprintDigest(pack.fingerprint().0);
    let extract_clauses = SdkClauseCount(pack.extract_clauses().0);
    CompiledMultiFileQuery {
        multi_pack: pack,
        multi_fingerprint,
        extract_clauses,
    }
}

/// Validate and convert an SDK `StreamRunRequest` into a core `StreamQueryRequest`.
pub(super) fn read_stream(request: StreamRunRequest) -> Result<StreamQueryRequest, RunError> {
    if request.stream_files.is_empty() {
        return Err(RunError::EmptyFiles);
    }
    if request
        .stream_files
        .iter()
        .any(|file| file.stream_path.0.trim().is_empty())
    {
        return Err(RunError::BlankPath);
    }
    let entries = request
        .stream_files
        .into_iter()
        .map(|entry| CoreStreamFileEntry {
            path: CoreBatchPath(entry.stream_path.0),
            estimated_bytes: CoreByteLength(entry.estimated_bytes.0),
        })
        .collect();
    Ok(StreamQueryRequest {
        stream_program: request.stream_program.compiled_pack,
        entries,
        stream_recording: to_core_recording(request.stream_recording),
    })
}

/// Convert an SDK `HostedCell` into a core `CompareCell`, rejecting invalid span bounds.
fn to_core_cell(cell: HostedCell) -> Result<CompareCell, RunError> {
    match cell {
        HostedCell::Absent => Ok(CompareCell::Absent),
        HostedCell::Text(text) => Ok(CompareCell::Text(Box::from(text.0.as_str()))),
        HostedCell::Number(num) => Ok(CompareCell::Number(num.0)),
        HostedCell::File(file) => {
            if file.0.trim().is_empty() {
                return Err(RunError::HostedSchemaMismatch);
            }
            Ok(CompareCell::File(Box::from(file.0.as_str())))
        }
        HostedCell::Span {
            span_file,
            span_start,
            span_end,
        } => {
            if span_file.0.trim().is_empty() || span_start.0 > span_end.0 {
                return Err(RunError::HostedSchemaMismatch);
            }
            Ok(CompareCell::Span {
                file: Box::from(span_file.0.as_str()),
                start: Offset::from(span_start.0),
                end: Offset::from(span_end.0),
            })
        }
    }
}

/// Convert a core `CompareCell` into an SDK `HostedCell`.
fn from_core_cell(cell: CompareCell) -> HostedCell {
    match cell {
        CompareCell::Absent => HostedCell::Absent,
        CompareCell::Text(text) => HostedCell::Text(SdkCellText(String::from(text.as_ref()))),
        CompareCell::Number(num) => HostedCell::Number(SdkCellNumber(num)),
        CompareCell::File(file) => HostedCell::File(BatchPath(String::from(file.as_ref()))),
        CompareCell::Span { file, start, end } => HostedCell::Span {
            span_file: BatchPath(String::from(file.as_ref())),
            span_start: ByteOffset(u32::from(start)),
            span_end: ByteOffset(u32::from(end)),
        },
    }
}

/// Wire validator checking unique hosted relation names and column declarations.
struct HostedTableSchema<'a> {
    /// Relation names already seen across the request's hosted tables.
    seen: BTreeSet<NameKeySchema<'a>>,
}

impl<'a> HostedTableSchema<'a> {
    /// Validate that every column name in one hosted table is non-blank and unique.
    fn check_columns(columns: &'a [SdkColumnName]) -> Result<(), RunError> {
        let mut col_names: BTreeSet<NameKeySchema<'a>> = BTreeSet::new();
        for col in columns {
            if col.0.trim().is_empty() || !col_names.insert(NameKeySchema(col.0.as_str())) {
                return Err(RunError::InvalidHostedRelation);
            }
        }
        Ok(())
    }

    /// Validate all hosted table names and column declarations prior to cell conversion.
    fn validate_all(&mut self, tables: &'a [HostedTable]) -> Result<(), RunError> {
        for table in tables {
            if table.table_name.0.trim().is_empty() {
                return Err(RunError::InvalidHostedRelation);
            }
            if table.table_name.0 == BUILTIN_FILES_RELATION {
                return Err(RunError::ReservedRelationName);
            }
            if !self.seen.insert(NameKeySchema(table.table_name.0.as_str())) {
                return Err(RunError::DuplicateRelationName);
            }
            Self::check_columns(&table.table_columns)?;
        }
        Ok(())
    }
}

/// Convert one validated SDK `HostedTable` into a core `RelationSet`.
fn convert_hosted_table(table: HostedTable) -> Result<RelationSet, RunError> {
    let col_len = table.table_columns.len();
    let columns: Box<[Box<str>]> = table
        .table_columns
        .into_iter()
        .map(|col| Box::from(col.0.as_str()))
        .collect();
    let rows: Vec<CompareRow> = table
        .table_rows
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
    Ok(RelationSet {
        name: Box::from(table.table_name.0.as_str()),
        columns,
        rows,
    })
}

/// Validate and convert an SDK `MultiFileRunRequest` into a core `MultiFileRequest`.
pub(super) fn read_multi_file(request: MultiFileRunRequest) -> Result<MultiFileRequest, RunError> {
    if request.multi_files.is_empty()
        && request.hosted_tables.is_empty()
        && request.additional_files.is_empty()
    {
        return Err(RunError::EmptyFiles);
    }
    if request
        .multi_files
        .iter()
        .any(|file| file.path.0.trim().is_empty())
        || request
            .additional_files
            .iter()
            .any(|extra| extra.corpus_path.0.trim().is_empty())
    {
        return Err(RunError::BlankPath);
    }
    let mut validator = HostedTableSchema {
        seen: BTreeSet::new(),
    };
    validator.validate_all(&request.hosted_tables)?;
    let files = request
        .multi_files
        .into_iter()
        .map(|file| CoreSourceFile {
            path: CoreBatchPath(file.path.0),
            source: CoreBatchBytes(file.source.0),
        })
        .collect();
    let additional_files = request
        .additional_files
        .into_iter()
        .map(|extra| CoreCorpusFileMeta {
            path: CoreBatchPath(extra.corpus_path.0),
            lines: CoreCorpusLineCount(extra.corpus_lines.0),
            bytes: CoreCorpusByteCount(extra.corpus_bytes.0),
        })
        .collect();
    let hosted_tables = request
        .hosted_tables
        .into_iter()
        .map(convert_hosted_table)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(MultiFileRequest {
        program: request.multi_program.multi_pack,
        files,
        additional_files,
        hosted_tables,
        recording: to_core_recording(request.multi_recording),
        rejected_policy: to_core_rejected_policy(request.rejected_policy),
    })
}

/// Convert a core `DirectHit` into an SDK-owned `MatchHit`.
const fn from_core_hit(hit: DirectHit) -> MatchHit {
    MatchHit {
        rule: RuleIndex(hit.rule.0),
        id: HitIdentity {
            anchor_start: ByteOffset(hit.id.start.0),
            anchor_end: ByteOffset(hit.id.end.0),
            anchor_kind: NodeKindCode(hit.id.kind.0),
        },
        start: ByteOffset(hit.start.0),
        end: ByteOffset(hit.end.0),
    }
}

/// Convert workflow `ByteSpan` diagnostics into SDK-owned `DiagnosticSpan`s.
fn from_core_spans(spans: Vec<ByteSpan>) -> Vec<DiagnosticSpan> {
    spans
        .into_iter()
        .map(|span| DiagnosticSpan {
            span_start: ByteOffset(u32::from(span.start)),
            span_end: ByteOffset(u32::from(span.end)),
        })
        .collect()
}

/// Convert core `CacheLoadOutcome` into SDK `CacheLoadOutcome`.
const fn from_core_cache_load(load: CoreCacheLoadOutcome) -> CacheLoadOutcome {
    match load {
        CoreCacheLoadOutcome::Disabled => CacheLoadOutcome::Disabled,
        CoreCacheLoadOutcome::Created => CacheLoadOutcome::Created,
        CoreCacheLoadOutcome::Loaded => CacheLoadOutcome::Loaded,
    }
}

/// Convert core `FileIndex` list into SDK `FileIndex` list.
fn from_core_indices(indices: Vec<CoreFileIndex>) -> Vec<FileIndex> {
    indices.into_iter().map(|idx| FileIndex(idx.0)).collect()
}

/// Convert workflow `FileFindings` into SDK-owned `FileFindings`.
fn from_core_findings(files: Vec<CoreFileFindings>) -> Vec<FileFindings> {
    files
        .into_iter()
        .map(|entry| FileFindings {
            file_index: FileIndex(entry.file_index.0),
            hits: entry.hits.into_iter().map(from_core_hit).collect(),
        })
        .collect()
}

/// Convert workflow `RejectedFile` entries into SDK-owned `RejectedFile` entries.
fn from_core_rejected(rejected: Vec<CoreRejectedFile>) -> Vec<RejectedFile> {
    rejected
        .into_iter()
        .map(|entry| RejectedFile {
            rejected_file_index: FileIndex(entry.file_index.0),
            rejected_path: BatchPath(entry.path.0),
            rejected_diagnostics: from_core_spans(entry.diagnostics),
        })
        .collect()
}

/// Convert workflow `FileDiagnostic` entries into SDK-owned `FileDiagnostic` entries.
fn from_core_diagnostics(diagnostics: Vec<CoreFileDiagnostic>) -> Vec<FileDiagnostic> {
    diagnostics
        .into_iter()
        .map(|entry| FileDiagnostic {
            diag_file_index: FileIndex(entry.file_index.0),
            diag_path: BatchPath(entry.path.0),
            diag_stage: match entry.stage {
                CoreDiagnosticStage::StageOne => DiagnosticStage::StageOne,
            },
            diag_spans: from_core_spans(entry.spans),
        })
        .collect()
}

/// Convert workflow `RecordedProfile` into an SDK-owned `RecordedProfile`.
fn from_core_profile(profile: CoreRecordedProfile) -> RecordedProfile {
    match profile {
        CoreRecordedProfile::Off => RecordedProfile::Off,
        CoreRecordedProfile::Recorded(prof) => RecordedProfile::Recorded(ProfileSummary {
            files_seen: SdkFileCount(prof.files_seen.0),
            files_screened_out: SdkFileCount(prof.files_screened_out.0),
            files_parsed: SdkFileCount(prof.files_parsed.0),
            nodes_visited: SdkNodeCount(prof.nodes_visited.0),
            anchor_dispatches: SdkDispatchCount(prof.anchor_dispatches.0),
            structural_hits: SdkHitCount(prof.structural_hits.0),
            emitted_hits: SdkHitCount(prof.emitted_hits.0),
        }),
    }
}

/// Convert a core `CompareHit` into an SDK-owned `CompareFinding`.
fn from_core_compare_hit(hit: CompareHit) -> CompareFinding {
    let compare_span = match hit.span {
        HitSpan::FileOnly => CompareHitSpan::FileOnly,
        HitSpan::Range(range) => CompareHitSpan::Range {
            range_start: ByteOffset(u32::from(range.start)),
            range_end: ByteOffset(u32::from(range.end)),
        },
    };
    let compare_cells = hit
        .cells
        .into_vec()
        .into_iter()
        .map(|(key, val)| CompareCellEntry {
            cell_column: SdkColumnName(String::from(key.as_ref())),
            cell_value: from_core_cell(val),
        })
        .collect();
    CompareFinding {
        compare_rule: RuleIndex(hit.rule.0),
        compare_file: BatchPath(String::from(hit.file.as_ref())),
        compare_span,
        compare_cells,
    }
}

/// Translate a workflow `QueryReport` into an SDK-owned `RunReport`.
pub(super) fn write_report(report: QueryReport) -> RunReport {
    RunReport {
        files: from_core_findings(report.files),
        rejected_files: from_core_rejected(report.rejected_files),
        diagnostics: from_core_diagnostics(report.diagnostics),
        live_file_indices: from_core_indices(report.live_file_indices),
        replayed_file_indices: from_core_indices(report.replayed_file_indices),
        stats: BatchStats {
            files_executed: SdkFileCount(report.stats.files_executed.0),
            files_from_cache: SdkFileCount(report.stats.files_from_cache.0),
            files_rejected: SdkFileCount(report.stats.files_rejected.0),
            files_rejected_live: SdkFileCount(report.stats.files_rejected_live.0),
        },
        cache_load: from_core_cache_load(report.cache_load),
        profile: from_core_profile(report.profile),
    }
}

/// Translate a workflow `StreamQueryReport` into an SDK-owned `StreamRunReport`.
pub(super) fn write_stream_report(report: StreamQueryReport) -> StreamRunReport {
    StreamRunReport {
        stream_live_indices: from_core_indices(report.live_file_indices),
        stream_replayed_indices: from_core_indices(report.replayed_file_indices),
        stream_stats: BatchStats {
            files_executed: SdkFileCount(report.stats.files_executed.0),
            files_from_cache: SdkFileCount(report.stats.files_from_cache.0),
            files_rejected: SdkFileCount(report.stats.files_rejected.0),
            files_rejected_live: SdkFileCount(report.stats.files_rejected_live.0),
        },
        stream_cache_load: from_core_cache_load(report.cache_load),
        stream_profile: from_core_profile(report.profile),
    }
}

/// Translate a workflow `MultiFileReport` into an SDK-owned `MultiFileRunReport`.
pub(super) fn write_multi_report(report: MultiFileReport) -> MultiFileRunReport {
    let completeness = match report.completeness {
        CoreComparisonCompleteness::Complete => ComparisonCompleteness::Complete,
        CoreComparisonCompleteness::PartialExcludedRejected { excluded_files } => {
            ComparisonCompleteness::PartialExcludedRejected {
                excluded_files: SdkFileCount(excluded_files.0),
            }
        }
    };
    MultiFileRunReport {
        multi_findings: from_core_findings(report.files),
        multi_rejected_files: from_core_rejected(report.rejected_files),
        multi_diagnostics: from_core_diagnostics(report.diagnostics),
        compare_hits: report
            .compare_hits
            .into_iter()
            .map(from_core_compare_hit)
            .collect(),
        completeness,
        multi_stats: MultiFileStats {
            multi_executed: SdkFileCount(report.stats.files_executed.0),
            multi_extracted: SdkFileCount(report.stats.files_extracted.0),
            multi_rejected: SdkFileCount(report.stats.files_rejected.0),
            rows_extracted: SdkExtractedRows(report.stats.rows_extracted.0),
            compare_clauses_executed: SdkClauseCount(report.stats.compare_clauses_executed.0),
        },
        multi_profile: from_core_profile(report.profile),
    }
}

/// Translate a workflow `QueryError` into an SDK-owned `RunError`.
pub(super) const fn map_query_error(err: QueryError) -> RunError {
    match err {
        QueryError::EmptyFiles => RunError::EmptyFiles,
        QueryError::Walk(_) => RunError::Walk,
        QueryError::CacheReadIo
        | QueryError::CacheWriteIo
        | QueryError::CacheLimitExceeded
        | QueryError::CacheCorrupt
        | QueryError::CacheDuplicateKey
        | QueryError::CacheLockTimeout => RunError::Cache,
        QueryError::EncodingOverflow => RunError::EncodingOverflow,
        QueryError::ProviderContractMismatch => RunError::ProviderContractMismatch,
        QueryError::WorkerPanicked => RunError::WorkerPanicked,
        QueryError::LoaderFailed => RunError::LoaderFailed,
        QueryError::SinkFailed => RunError::SinkFailed,
        QueryError::EmptyProviderIdentity
        | QueryError::EmptyRulePack
        | QueryError::BlankRule
        | QueryError::InvalidVocabulary
        | QueryError::RuleOrdinalMismatch => RunError::InvalidSpec,
        QueryError::PatternPlanFailed
        | QueryError::ComparePlanFailed
        | QueryError::ConflictingExtractSchema
        | QueryError::DirectCompile(_)
        | QueryError::CompareCompile(_) => RunError::Compile,
        QueryError::CompareExec(_) => RunError::Compare,
        QueryError::ReservedRelationName => RunError::ReservedRelationName,
        QueryError::DuplicateRelationName => RunError::DuplicateRelationName,
        QueryError::InvalidHostedRelation => RunError::InvalidHostedRelation,
        QueryError::HostedSchemaMismatch => RunError::HostedSchemaMismatch,
        QueryError::IncompleteStageOne => RunError::IncompleteStageOne,
        QueryError::DuplicateFilePath => RunError::DuplicateFilePath,
    }
}
