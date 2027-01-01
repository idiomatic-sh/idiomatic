//! Checked wire shapes and workflow translations for unified query compilation and execution.

use crate::public::query::errors::Error;
use crate::public::query::types::{
    ByteOffset, ByteSpan, CacheOutcome, CompileErrorDetail, Diagnostic, Field, FieldName,
    FieldNumber, FieldText, FieldValue, FileCount, FileExecutable, FileMeta, FilePath,
    FileReadability, Files, QueryResult, RejectedFile, Report, Rule, RuleCount, RuleId, SourceFile,
    Span, Stats, StreamItem, StreamReport,
};
#[cfg(feature = "instrumentation")]
use crate::public::query::types::{DispatchCount, NodeCount};
use instrumentation::PointName;
use ryo_engine::inbound::use_cases::query::errors::QueryError as CoreQueryError;
#[cfg(feature = "instrumentation")]
use ryo_engine::inbound::use_cases::query::types::RecordedProfile;
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes as CoreBatchBytes, BatchFiles, BatchPath as CoreBatchPath, BatchReport,
    BatchRequest, BuiltRuleEntry, CacheLoadOutcome as CoreCacheLoadOutcome, CompilePackRequest,
    CompiledPack, DiskFileEntry, FileContextMeta, FileDiagnostic, FileFindings, FileIndex,
    FileModulePath, PackRuleCount, ProfileRecording as CoreProfileRecording, PullStreamSummary,
    RejectedFile as CoreRejectedFile, RejectedFilePolicy as CoreRejectedFilePolicy,
    RuleName as CoreRuleName, SourceFile as CoreSourceFile, StreamStep,
};
use ryo_language::{ByteSpan as CoreByteSpan, Count, Flag};
use ryo_operators::compare::schema::{EvalCell, EvalHit, HitSpan as CoreHitSpan};
use ryo_operators::direct_match::schema::DirectHit;
use ryo_plan::query_builder::schema::MultiQuerySpec;
use ryo_plan::select::errors::ArenaLowerError;
use ryo_plan::select::types::Query;
use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::path::{Component, Path};
use std::sync::Arc;
use std::vec::IntoIter as VecIntoIter;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Closed measurement-point vocabulary emitted by `QueryEntryService` and `ProgramHandle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueryPointSchema {
    /// Measured execution of `Client::compile`.
    Compile,
    /// Measured execution of `Program::query`.
    Query,
}

impl From<QueryPointSchema> for PointName {
    fn from(point: QueryPointSchema) -> Self {
        match point {
            QueryPointSchema::Compile => instrumentation::point_literal(b"sdk.compile"),
            QueryPointSchema::Query => instrumentation::point_literal(b"sdk.query"),
        }
    }
}

/// Return the closed instrumentation point name for `Client::compile`.
pub(super) fn compile_point() -> PointName {
    PointName::from(QueryPointSchema::Compile)
}

/// Return the closed instrumentation point name for `Program::query`.
pub(super) fn query_point() -> PointName {
    PointName::from(QueryPointSchema::Query)
}

/// Borrowed path key used for set/map deduplication without bare `&str` keys.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PathKeySchema<'a>(&'a str);

/// Wire shape for caller-supplied file batches combined with a compiled pack and profiling mode.
#[derive(Clone, Debug)]
pub(super) struct QueryFilesSchema {
    /// Compiled engine pack bound to the executing `Program`.
    pub(super) pack: CompiledPack,
    /// Caller-supplied in-memory or on-disk file batch.
    pub(super) files: Files,
    /// Explicit Stage-1 profiling recording policy (`Off` unless `*_profiled` is invoked).
    pub(super) recording: CoreProfileRecording,
}

/// Validated pull-stream request paired with shared public file paths indexed by `FileIndex`.
#[derive(Clone, Debug)]
pub(super) struct StreamReadSchema {
    /// Validated engine batch request passed to `QueryUseCase::open_stream`.
    pub(super) request: BatchRequest,
    /// Ordered public file paths matching engine `FileIndex` assignment.
    pub(super) paths: Arc<[FilePath]>,
}

/// Refusal emitted when `QueryFilesSchema` fails boundary validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum QueryFilesSchemaError {
    /// The supplied batch contained no files.
    #[error("query batch is empty")]
    EmptyFiles,
    /// A file entry carried a blank path or disk root was empty.
    #[error("source file path is blank")]
    BlankPath,
    /// A disk file entry contained an absolute path, NUL byte, or parent-directory traversal.
    #[error("disk source file path is not a safe repository-relative path")]
    InvalidPath,
}

/// Validate that a `Files::Disk` path is non-blank and strictly repository-relative without traversal.
fn validate_disk_relative_path(raw: &str) -> Result<(), QueryFilesSchemaError> {
    if raw.trim().is_empty() {
        return Err(QueryFilesSchemaError::BlankPath);
    }
    if raw.contains('\0') {
        return Err(QueryFilesSchemaError::InvalidPath);
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err(QueryFilesSchemaError::InvalidPath);
    }
    let mut saw_normal = Flag::Lowered;
    for comp in path.components() {
        match comp {
            Component::Normal(_) => saw_normal = Flag::Raised,
            Component::Prefix(_) | Component::RootDir | Component::ParentDir => {
                return Err(QueryFilesSchemaError::InvalidPath);
            }
            Component::CurDir => {}
        }
    }
    if saw_normal == Flag::Lowered {
        return Err(QueryFilesSchemaError::InvalidPath);
    }
    Ok(())
}

/// Convert SDK [`FileMeta`] into engine [`FileContextMeta`].
fn to_core_meta(meta: FileMeta) -> FileContextMeta {
    FileContextMeta {
        executable: match meta.executable {
            FileExecutable::Standard => Flag::Lowered,
            FileExecutable::Executable => Flag::Raised,
        },
        readable: match meta.readable {
            FileReadability::Readable => Flag::Raised,
            FileReadability::Unreadable => Flag::Lowered,
        },
        module: FileModulePath(Box::from(meta.module.0.as_ref())),
    }
}

/// Convert SDK [`SourceFile`] into engine [`CoreSourceFile`].
fn to_core_source_file(file: SourceFile) -> CoreSourceFile {
    CoreSourceFile {
        path: CoreBatchPath(String::from(file.path.0.as_ref())),
        source: CoreBatchBytes(file.bytes.0),
        meta: to_core_meta(file.meta),
    }
}

impl TryFrom<QueryFilesSchema> for BatchRequest {
    type Error = QueryFilesSchemaError;

    fn try_from(schema: QueryFilesSchema) -> Result<Self, Self::Error> {
        let files = match schema.files {
            Files::Memory(files) => {
                if files.is_empty() {
                    return Err(QueryFilesSchemaError::EmptyFiles);
                }
                if files.iter().any(|file| file.path.0.trim().is_empty()) {
                    return Err(QueryFilesSchemaError::BlankPath);
                }
                BatchFiles::Memory(files.into_iter().map(to_core_source_file).collect())
            }
            Files::Disk {
                root,
                files,
                overrides,
            } => {
                if files.is_empty() && overrides.is_empty() {
                    return Err(QueryFilesSchemaError::EmptyFiles);
                }
                if root.as_os_str().is_empty() {
                    return Err(QueryFilesSchemaError::BlankPath);
                }
                let validated_files = files
                    .into_iter()
                    .map(|entry| {
                        validate_disk_relative_path(entry.path.0.as_ref())?;
                        Ok(DiskFileEntry {
                            path: CoreBatchPath(String::from(entry.path.0.as_ref())),
                            module: FileModulePath(Box::from(entry.module.0.as_ref())),
                        })
                    })
                    .collect::<Result<Vec<DiskFileEntry>, QueryFilesSchemaError>>()?;
                let validated_overrides = overrides
                    .into_iter()
                    .map(|entry| {
                        validate_disk_relative_path(entry.path.0.as_ref())?;
                        Ok(to_core_source_file(entry))
                    })
                    .collect::<Result<Vec<CoreSourceFile>, QueryFilesSchemaError>>()?;
                BatchFiles::Disk {
                    root,
                    files: validated_files,
                    overrides: validated_overrides,
                }
            }
        };
        Ok(Self {
            program: schema.pack,
            files,
            additional_files: Vec::new(),
            recording: schema.recording,
            rejected_policy: CoreRejectedFilePolicy::ExcludeFromComparison,
        })
    }
}

/// Map a `QueryFilesSchemaError` into a public `Error`.
const fn map_files_schema_error(err: QueryFilesSchemaError) -> Error {
    match err {
        QueryFilesSchemaError::EmptyFiles => Error::EmptyFiles,
        QueryFilesSchemaError::BlankPath => Error::BlankPath,
        QueryFilesSchemaError::InvalidPath => Error::InvalidPath,
    }
}

/// Collect ordered public file paths matching `QueryUseCase::merge_disk_entries` ordering.
fn collect_request_paths(files: &BatchFiles) -> Arc<[FilePath]> {
    match files {
        BatchFiles::Memory(entries) => entries
            .iter()
            .map(|entry| FilePath(Arc::from(entry.path.0.as_str())))
            .collect(),
        BatchFiles::Disk {
            files, overrides, ..
        } => {
            let mut seen: BTreeSet<PathKeySchema<'_>> = BTreeSet::new();
            let mut ordered = Vec::with_capacity(files.len().saturating_add(overrides.len()));
            for disk in files {
                seen.extend([PathKeySchema(disk.path.0.as_str())]);
                ordered.push(FilePath(Arc::from(disk.path.0.as_str())));
            }
            for ov in overrides {
                if !seen.contains(&PathKeySchema(ov.path.0.as_str())) {
                    ordered.push(FilePath(Arc::from(ov.path.0.as_str())));
                }
            }
            Arc::from(ordered)
        }
    }
}

/// Decode and validate a file batch into a core `BatchRequest`.
pub(super) fn read(
    pack: CompiledPack,
    files: Files,
    recording: CoreProfileRecording,
) -> Result<BatchRequest, Error> {
    BatchRequest::try_from(QueryFilesSchema {
        pack,
        files,
        recording,
    })
    .map_err(map_files_schema_error)
}

/// Decode and validate a file batch into a `StreamReadSchema` for `QueryUseCase::open_stream`.
pub(super) fn read_stream(
    pack: CompiledPack,
    files: Files,
    recording: CoreProfileRecording,
) -> Result<StreamReadSchema, Error> {
    let request = read(pack, files, recording)?;
    let paths = collect_request_paths(&request.files);
    Ok(StreamReadSchema { request, paths })
}

/// Validated rule list carrying ordered rule identifiers and query builders.
pub(super) struct CheckedRulesSchema {
    /// Ordered rule identifiers indexed by compiled rule ordinal.
    pub(super) rule_ids: Arc<[RuleId]>,
    /// Ordered `(ordinal, core_rule_name, query)` triples ready for ordinal-scoped lowering.
    pub(super) entries: Vec<(Count, CoreRuleName, Query)>,
}

/// Validate caller rules at the edge and reject blank or duplicate IDs.
pub(super) fn read_rules(rules: Vec<Rule>) -> Result<CheckedRulesSchema, Error> {
    if rules.is_empty() {
        return Err(Error::InvalidSpec);
    }
    let mut seen: BTreeSet<PathKeySchema<'_>> = BTreeSet::new();
    for rule in &rules {
        let id = rule.id.0.as_ref();
        if id.trim().is_empty() || !seen.insert(PathKeySchema(id)) {
            return Err(Error::InvalidSpec);
        }
    }
    let rule_ids: Arc<[RuleId]> = rules.iter().map(|r| RuleId(Arc::clone(&r.id.0))).collect();
    let entries = rules
        .into_iter()
        .enumerate()
        .map(|(idx, rule)| {
            (
                Count(idx),
                CoreRuleName(Box::from(rule.id.0.as_ref())),
                rule.query,
            )
        })
        .collect();
    Ok(CheckedRulesSchema { rule_ids, entries })
}

/// Assemble a core `CompilePackRequest` from lowered rule entries.
pub(super) fn build_compile_request(
    rules: Vec<(CoreRuleName, MultiQuerySpec)>,
) -> CompilePackRequest {
    CompilePackRequest::FromBuilt {
        rules: rules
            .into_iter()
            .map(|(name, spec)| BuiltRuleEntry { name, spec })
            .collect(),
        settings: Vec::new(),
    }
}

/// Translate a selector lowering fault into `Error::Compile`.
pub(super) fn map_select_error(err: ArenaLowerError) -> Error {
    Error::Compile(CompileErrorDetail(Box::from(err.to_string())))
}

/// Convert a core `ByteSpan` into a public `ByteSpan`.
pub(super) fn from_core_span(span: CoreByteSpan) -> ByteSpan {
    ByteSpan {
        start: ByteOffset(u32::from(span.start)),
        end: ByteOffset(u32::from(span.end)),
    }
}

/// Map a core `CacheLoadOutcome` into public [`CacheOutcome`].
const fn from_core_cache_load(outcome: CoreCacheLoadOutcome) -> CacheOutcome {
    match outcome {
        CoreCacheLoadOutcome::Disabled => CacheOutcome::Disabled,
        CoreCacheLoadOutcome::Created => CacheOutcome::Created,
        CoreCacheLoadOutcome::Loaded => CacheOutcome::Loaded,
    }
}

/// Convert a core `EvalCell` into a `FieldValue`.
fn from_core_cell(cell: EvalCell) -> FieldValue {
    match cell {
        EvalCell::Absent | EvalCell::Witness(_) => FieldValue::Absent,
        EvalCell::Text(text) => FieldValue::Text(FieldText(String::from(text.as_ref()))),
        EvalCell::Number(num) => FieldValue::Number(FieldNumber(num)),
        EvalCell::File(file) => FieldValue::File(FilePath(Arc::from(file.as_ref()))),
        EvalCell::Span { file, start, end } => FieldValue::Span {
            file: FilePath(Arc::from(file.as_ref())),
            span: ByteSpan {
                start: ByteOffset(u32::from(start)),
                end: ByteOffset(u32::from(end)),
            },
        },
    }
}

/// Resolve a zero-based compiled rule ordinal into its stamped [`RuleId`].
fn resolve_rule_id(rule_ids: &[RuleId], ordinal: usize) -> Result<RuleId, Error> {
    let found = rule_ids.get(ordinal).ok_or(Error::Evaluation)?;
    Ok(RuleId(Arc::clone(&found.0)))
}

/// Convert one Stage-1 `DirectHit` and shared `file_path` into a unified [`QueryResult`].
pub(super) fn from_core_direct_hit(
    hit: DirectHit,
    file_path: &FilePath,
    rule_ids: &[RuleId],
) -> Result<QueryResult, Error> {
    Ok(QueryResult {
        rule: resolve_rule_id(rule_ids, hit.rule.0)?,
        file: FilePath(Arc::clone(&file_path.0)),
        span: Span::Range(ByteSpan {
            start: ByteOffset(hit.start.0),
            end: ByteOffset(hit.end.0),
        }),
        fields: Vec::new(),
    })
}

/// Convert a core `EvalHit` into a unified `QueryResult`.
pub(super) fn from_core_eval_hit(hit: EvalHit, rule_ids: &[RuleId]) -> Result<QueryResult, Error> {
    let rule = resolve_rule_id(rule_ids, hit.rule.0)?;
    let span = match hit.span {
        CoreHitSpan::FileOnly => Span::File,
        CoreHitSpan::Range(range) => Span::Range(from_core_span(range)),
    };
    let fields = hit
        .cells
        .into_vec()
        .into_iter()
        .map(|(key, val)| Field {
            name: FieldName(String::from(key.as_ref())),
            value: from_core_cell(val),
        })
        .collect();
    Ok(QueryResult {
        rule,
        file: FilePath(Arc::from(hit.file.as_ref())),
        span,
        fields,
    })
}

/// Collect sorted file paths from `indices` resolved through `path_by_index`.
fn collect_sorted_paths(
    indices: &[FileIndex],
    path_by_index: &BTreeMap<FileIndex, FilePath>,
) -> Vec<FilePath> {
    let mut out = Vec::with_capacity(indices.len());
    for idx in indices {
        if let Some(path) = path_by_index.get(idx) {
            out.push(FilePath(Arc::clone(&path.0)));
        }
    }
    out.sort_unstable();
    out
}

/// Collect sorted file paths from `indices` resolved through slice `paths`.
fn collect_sorted_slice_paths(indices: &[FileIndex], paths: &[FilePath]) -> Vec<FilePath> {
    let mut out = Vec::with_capacity(indices.len());
    for idx in indices {
        if let Some(path) = paths.get(idx.0) {
            out.push(FilePath(Arc::clone(&path.0)));
        }
    }
    out.sort_unstable();
    out
}

fn map_rejected_files(entries: Vec<CoreRejectedFile>) -> Vec<RejectedFile> {
    let mut rejected: Vec<RejectedFile> = entries
        .into_iter()
        .map(|file| RejectedFile {
            path: FilePath(Arc::from(file.path.0.as_str())),
            spans: file.diagnostics.into_iter().map(from_core_span).collect(),
        })
        .collect();
    rejected.sort_unstable_by(|lhs, rhs| lhs.path.cmp(&rhs.path));
    rejected
}

fn map_diagnostics(entries: Vec<FileDiagnostic>) -> Vec<Diagnostic> {
    let total = entries.iter().map(|entry| entry.spans.len()).sum::<usize>();
    let mut diagnostics = Vec::with_capacity(total);
    entries.into_iter().for_each(|entry| {
        if entry.spans.is_empty() {
            return;
        }
        let file = FilePath(Arc::from(entry.path.0.as_str()));
        diagnostics.extend(entry.spans.into_iter().map(|span| Diagnostic {
            file: FilePath(Arc::clone(&file.0)),
            span: from_core_span(span),
        }));
    });
    diagnostics.sort_unstable();
    diagnostics.dedup();
    diagnostics
}

/// Translate a workflow `BatchReport` into a unified `Report` preserving engine publication order.
pub(super) fn write_report(
    report: BatchReport,
    rule_ids: &[RuleId],
    compiled_rules: PackRuleCount,
) -> Result<Report, Error> {
    let total_hits = report
        .files
        .iter()
        .map(|file| file.hits.len())
        .sum::<usize>()
        + report.compare_hits.len();
    let mut results = Vec::with_capacity(total_hits);
    let mut path_by_index: BTreeMap<FileIndex, FilePath> = BTreeMap::new();
    report.files.into_iter().try_for_each(|file| {
        let file_path = FilePath(Arc::from(file.path.0.as_str()));
        drop(path_by_index.insert(file.file_index, FilePath(Arc::clone(&file_path.0))));
        if file.hits.is_empty() {
            return Ok(());
        }
        file.hits.into_iter().try_for_each(|hit| {
            results.push(from_core_direct_hit(hit, &file_path, rule_ids)?);
            Ok::<(), Error>(())
        })
    })?;
    report.compare_hits.into_iter().try_for_each(|hit| {
        results.push(from_core_eval_hit(hit, rule_ids)?);
        Ok::<(), Error>(())
    })?;
    let rejected_files = map_rejected_files(report.rejected_files);
    let evaluated_files = collect_sorted_paths(&report.live_file_indices, &path_by_index);
    let replayed_files = collect_sorted_paths(&report.replayed_file_indices, &path_by_index);
    let unreadable_files = collect_sorted_paths(&report.unreadable_file_indices, &path_by_index);
    #[cfg(feature = "instrumentation")]
    let (nodes_visited, anchor_dispatches) = match report.profile {
        RecordedProfile::Recorded(prof) => (
            NodeCount(prof.nodes_visited.0),
            DispatchCount(prof.anchor_dispatches.0),
        ),
        RecordedProfile::Off => (NodeCount(0_usize), DispatchCount(0_usize)),
    };
    let stats = Stats {
        files_evaluated: FileCount(report.live_file_indices.len()),
        files_replayed: FileCount(report.replayed_file_indices.len()),
        evaluated_files,
        replayed_files,
        unreadable_files,
        cache: from_core_cache_load(report.cache_load),
        rules_compiled: RuleCount(compiled_rules.0),
        #[cfg(feature = "instrumentation")]
        nodes_visited,
        #[cfg(feature = "instrumentation")]
        anchor_dispatches,
    };
    Ok(Report {
        results,
        rejected_files,
        diagnostics: map_diagnostics(report.diagnostics),
        stats,
    })
}

/// Assemble a [`StreamReport`] from a completed engine `PullStreamSummary`.
fn write_stream_summary(
    summary: PullStreamSummary,
    paths: &[FilePath],
    compiled_rules: PackRuleCount,
) -> StreamReport {
    let rejected_files = map_rejected_files(summary.rejected_files);
    let diagnostics = map_diagnostics(summary.diagnostics);
    let evaluated_files = collect_sorted_slice_paths(&summary.live_file_indices, paths);
    let replayed_files = collect_sorted_slice_paths(&summary.replayed_file_indices, paths);
    let unreadable_files = collect_sorted_slice_paths(&summary.unreadable_file_indices, paths);
    #[cfg(feature = "instrumentation")]
    let (nodes_visited, anchor_dispatches) = match summary.profile {
        RecordedProfile::Recorded(prof) => (
            NodeCount(prof.nodes_visited.0),
            DispatchCount(prof.anchor_dispatches.0),
        ),
        RecordedProfile::Off => (NodeCount(0_usize), DispatchCount(0_usize)),
    };
    let stats = Stats {
        files_evaluated: FileCount(summary.live_file_indices.len()),
        files_replayed: FileCount(summary.replayed_file_indices.len()),
        evaluated_files,
        replayed_files,
        unreadable_files,
        cache: from_core_cache_load(summary.cache_load),
        rules_compiled: RuleCount(compiled_rules.0),
        #[cfg(feature = "instrumentation")]
        nodes_visited,
        #[cfg(feature = "instrumentation")]
        anchor_dispatches,
    };

    StreamReport {
        rejected_files,
        diagnostics,
        stats,
    }
}

/// Explicit per-step cursor state yielding one [`StreamItem`] per `next()` without allocating a window `Vec`.
enum StepCursorStateSchema {
    Error(Error),
    Window {
        files: VecIntoIter<FileFindings>,
        active_path: FilePath,
        active_hits: VecIntoIter<DirectHit>,
    },
    Finish {
        compare_hits: VecIntoIter<EvalHit>,
        summary: Box<PullStreamSummary>,
    },
    Exhausted,
}

/// Lazy per-item pull-stream cursor over one incremental engine `StreamStep`.
pub(super) struct StreamStepCursorSchema {
    paths: Arc<[FilePath]>,
    rule_ids: Arc<[RuleId]>,
    compiled_rules: PackRuleCount,
    state: StepCursorStateSchema,
}

impl Iterator for StreamStepCursorSchema {
    type Item = Result<StreamItem, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.state {
            StepCursorStateSchema::Exhausted => None,
            StepCursorStateSchema::Error(_) => {
                let prev = mem::replace(&mut self.state, StepCursorStateSchema::Exhausted);
                match prev {
                    StepCursorStateSchema::Error(err) => Some(Err(err)),
                    StepCursorStateSchema::Window { .. }
                    | StepCursorStateSchema::Finish { .. }
                    | StepCursorStateSchema::Exhausted => None,
                }
            }
            StepCursorStateSchema::Window {
                files,
                active_path,
                active_hits,
            } => {
                let next_hit = loop {
                    if let Some(hit) = active_hits.next() {
                        break Some(hit);
                    }
                    let Some(file) = files.next() else {
                        break None;
                    };
                    *active_path = FilePath(Arc::from(file.path.0.as_str()));
                    *active_hits = file.hits.into_iter();
                };
                match next_hit {
                    Some(hit) => Some(
                        from_core_direct_hit(hit, active_path, &self.rule_ids)
                            .map(StreamItem::Result),
                    ),
                    None => {
                        self.state = StepCursorStateSchema::Exhausted;
                        None
                    }
                }
            }
            StepCursorStateSchema::Finish { compare_hits, .. } => {
                if let Some(hit) = compare_hits.next() {
                    return Some(from_core_eval_hit(hit, &self.rule_ids).map(StreamItem::Result));
                }
                let prev = mem::replace(&mut self.state, StepCursorStateSchema::Exhausted);
                match prev {
                    StepCursorStateSchema::Finish { summary, .. } => Some(Ok(StreamItem::Done(
                        write_stream_summary(*summary, &self.paths, self.compiled_rules),
                    ))),
                    StepCursorStateSchema::Error(_)
                    | StepCursorStateSchema::Window { .. }
                    | StepCursorStateSchema::Exhausted => None,
                }
            }
        }
    }
}

/// Translate an incremental engine `StreamStep` stream into a lazy per-item `StreamItem` iterator.
pub(super) fn write_stream<'a, S>(
    stream: S,
    paths: Arc<[FilePath]>,
    rule_ids: Arc<[RuleId]>,
    compiled_rules: PackRuleCount,
) -> impl Iterator<Item = Result<StreamItem, Error>> + 'a
where
    S: Iterator<Item = Result<StreamStep, CoreQueryError>> + 'a,
{
    stream.flat_map(move |step| {
        stream_step_cursor(
            step,
            Arc::clone(&paths),
            Arc::clone(&rule_ids),
            compiled_rules,
        )
    })
}

/// Open a lazy per-item [`StreamStepCursorSchema`] over one incremental engine `StreamStep`.
pub(super) fn stream_step_cursor(
    step: Result<StreamStep, CoreQueryError>,
    paths: Arc<[FilePath]>,
    rule_ids: Arc<[RuleId]>,
    compiled_rules: PackRuleCount,
) -> StreamStepCursorSchema {
    let state = match step {
        Err(err) => StepCursorStateSchema::Error(map_query_error(err)),
        Ok(StreamStep::Window(files)) => StepCursorStateSchema::Window {
            files: files.into_iter(),
            active_path: FilePath(Arc::from("")),
            active_hits: Vec::new().into_iter(),
        },
        Ok(StreamStep::Done {
            compare_hits,
            summary,
        }) => StepCursorStateSchema::Finish {
            compare_hits: compare_hits.into_iter(),
            summary,
        },
    };
    StreamStepCursorSchema {
        paths,
        rule_ids,
        compiled_rules,
        state,
    }
}

/// Translate a workflow `CoreQueryError` into an `Error`.
pub(super) fn map_query_error(err: CoreQueryError) -> Error {
    match err {
        CoreQueryError::EmptyFiles => Error::EmptyFiles,
        CoreQueryError::DuplicateFilePath => Error::DuplicateFilePath,
        CoreQueryError::LoaderFailed => Error::Io,
        CoreQueryError::CacheReadIo
        | CoreQueryError::CacheWriteIo
        | CoreQueryError::CacheLimitExceeded
        | CoreQueryError::CacheCorrupt
        | CoreQueryError::CacheDuplicateKey
        | CoreQueryError::CacheLockTimeout => Error::Cache,
        CoreQueryError::EmptyLanguages
        | CoreQueryError::DuplicateLanguageName
        | CoreQueryError::EmptyProviderIdentity
        | CoreQueryError::EmptyRulePack
        | CoreQueryError::BlankRule
        | CoreQueryError::InvalidVocabulary
        | CoreQueryError::RuleOrdinalMismatch
        | CoreQueryError::ReservedRelationName
        | CoreQueryError::DuplicateRelationName => Error::InvalidSpec,
        compile_err @ (CoreQueryError::UnknownLanguage { .. }
        | CoreQueryError::AmbiguousLanguage { .. }
        | CoreQueryError::PatternPlanFailed { .. }
        | CoreQueryError::ComparePlanFailed { .. }
        | CoreQueryError::ConflictingExtractSchema
        | CoreQueryError::DirectCompile(_)
        | CoreQueryError::CompareCompile(_)) => {
            Error::Compile(CompileErrorDetail(Box::from(compile_err.to_string())))
        }
        CoreQueryError::Walk(_)
        | CoreQueryError::CompareExec(_)
        | CoreQueryError::IncompleteStageOne
        | CoreQueryError::WorkerPanicked
        | CoreQueryError::SinkFailed
        | CoreQueryError::EncodingOverflow
        | CoreQueryError::ProviderContractMismatch => Error::Evaluation,
    }
}
