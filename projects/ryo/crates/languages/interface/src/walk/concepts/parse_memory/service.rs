//! Uniform syntax-only parse-memory multiplier contract check shared by every language adapter.

use super::constants::{MIN_PARSE_MEMORY_SAMPLE_BYTES, RENDER_PROBE_CONTEXT};
use super::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
use super::interface::ParseMemory;
use super::types::{
    BrokenManifestProbe, HeapBytes, ParseMemoryReport, ParseMemorySample, ScratchShrinkReport,
    ScratchShrinkSample,
};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    ByteSlice, Bytes, FilePath, GivenProjectInventory, ObservedEntries, ProjectSearchScope,
    Repository, RootPath, SourcePath,
};
use crate::connection::concepts::language_connection::interface::NumberedReader;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::manifest::types::{
    ManifestFile, ManifestText, PerFileSupport, ProjectRequest,
};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::constants::UNRENDERED_LANGUAGE_REASON;
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{
    FieldRequest, FileCompleteness, FillCompleteness, LanguageNaming, NoteRequest, Recognition,
    RenderSupport, VisitRequest, WalkRequest, WordRequest,
};
use core::hint::black_box;
use instrumentation::Instruments;
use ryo_operators::{RenderContext, RenderOutcome, RenderRequest};
use ryo_relations::{
    catalog::types::Relation,
    cells::types::FileId,
    row_writer::interface::Rows,
    row_writer::types::{Missing, ReportText},
};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::trees::interface::TreesServicePort as FileTrees;

/// Checks syntax-only parse budgets on the adapter's worker.
#[derive(Debug)]
pub struct ParseMemoryService<'i, I: Instruments, T> {
    /// Factory for the fresh tree used for each measured visit.
    trees: T,
    /// Worker used for the parse request.
    instruments: &'i I,
}

impl<'i, I: Instruments, T: FileTrees> ParseMemoryService<'i, I, T> {
    /// Bind the checker to the adapter worker.
    #[must_use = "use the bound checker to verify a parse budget"]
    pub const fn new(trees: T, instruments: &'i I) -> Self {
        Self { trees, instruments }
    }
}

impl ParseMemoryReport {
    /// Returns the hard peak-heap byte budget (`source_bytes * max_multiplier`).
    #[must_use = "discarding the computed byte budget drops the ceiling calculation"]
    pub fn budget_bytes(&self) -> HeapBytes {
        let source = usize::from(self.source_bytes);
        let mult = usize::try_from(u32::from(self.max_multiplier)).unwrap_or(usize::MAX);
        HeapBytes::from(source.saturating_mul(mult))
    }

    /// Returns the observed `peak_heap_bytes / source_bytes` ratio in integer hundredths
    /// (for example `1425` represents `14.25x`).
    #[must_use = "discarding the multiplier drops the measured memory amplification"]
    pub fn multiplier_hundredths(&self) -> Count {
        let source = usize::from(self.source_bytes);
        let peak = usize::from(self.peak_heap_bytes);
        if source == 0_usize {
            return Count::from(0_usize);
        }
        Count::from(peak.saturating_mul(100_usize) / source)
    }
}

/// Runs a syntax-only walk (`words = Unwanted`, `notes = Unwanted`, `fields = Unwanted`)
/// over a realistic ~200-300 KB source file and enforces `peak_heap_bytes <= max_multiplier * source_bytes`.
///
/// The caller supplies `peak_heap_bytes` (typically `|| HeapBytes::from(dhat::HeapStats::get().max_bytes)`
/// inside a fresh `dhat::Profiler` scope constructed after allocating `sample.source`) so peak live
/// heap across parser arenas and `FileTree` projection is measured with zero semantic fills requested.
///
/// # Errors
///
/// Returns [`ParseMemoryError`] if the sample is smaller than [`MIN_PARSE_MEMORY_SAMPLE_BYTES`],
/// the walk fails, syntax or fill completeness is incomplete, the resulting tree is empty, or
/// peak heap bytes exceed `sample.max_multiplier * sample.source.len()`.
pub fn check_parse_memory_multiplier<P, Tree>(
    linked: &LanguageConnection<Tree>,
    mut tree: Tree,
    sample: ParseMemorySample<'_>,
    mut peak_heap_bytes: P,
) -> Result<ParseMemoryReport, ParseMemoryError>
where
    P: FnMut() -> HeapBytes,
    Tree: TreeReadServicePort,
{
    let source_bytes = <&[u8]>::from(sample.source).len();
    if source_bytes < MIN_PARSE_MEMORY_SAMPLE_BYTES {
        return Err(ParseMemoryError::SampleTooSmall {
            source_bytes: Count::from(source_bytes),
            min_bytes: Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES),
        });
    }

    let mut reader = linked.walk().open();
    let mut symbols = Symbols::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: sample.path,
            file: FileId::from(0_u32),
            source: sample.source,
            fields: FieldRequest::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };

    let mut syntax = SyntaxCompleteness::Complete;
    let mut fills = FillCompleteness::Complete;
    let mut elements = Count::from(0_usize);
    let mut peak_during = HeapBytes::from(0_usize);

    reader.visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
        syntax = file.completeness.syntax;
        fills = file.facts.fills_are_complete();
        elements = file.tree.element_count();
        let _tree = black_box(file.tree);
        peak_during = peak_heap_bytes();
    })?;

    let peak_after = peak_heap_bytes();
    let peak = if peak_after > peak_during {
        peak_after
    } else {
        peak_during
    };

    if syntax != SyntaxCompleteness::Complete {
        return Err(ParseMemoryError::IncompleteSyntax(syntax));
    }
    if fills != FillCompleteness::Complete {
        return Err(ParseMemoryError::IncompleteFills(fills));
    }
    if usize::from(elements) == 0_usize {
        return Err(ParseMemoryError::EmptyTree);
    }

    let report = ParseMemoryReport {
        source_bytes: Count::from(source_bytes),
        peak_heap_bytes: peak,
        element_count: elements,
        max_multiplier: sample.max_multiplier,
    };
    let budget = report.budget_bytes();
    if peak > budget {
        return Err(ParseMemoryError::MultiplierExceeded {
            source_bytes: report.source_bytes,
            peak_heap_bytes: peak,
            max_multiplier: sample.max_multiplier,
            budget_bytes: budget,
        });
    }

    Ok(report)
}

/// Runs one shrink-contract file visit with fresh `FileTree` and `Symbols` that drop on return.
fn run_shrink_visit<R>(
    reader: &mut R,
    mut tree: R::Tree,
    path: SourcePath<'_>,
    file_id: FileId,
    source: ByteSlice<'_>,
) -> Result<Count, ScratchShrinkError>
where
    R: NumberedReader + ?Sized,
{
    let mut symbols = Symbols::default();
    let mut elements = Count::from(0_usize);
    let visit = VisitRequest {
        request: WalkRequest {
            path,
            file: file_id,
            source,
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Wanted,
        words: WordRequest::Wanted,
    };
    reader.visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
        elements = file.tree.element_count();
        let _notes = black_box(file.notes);
        let _words = black_box(file.words);
    })?;
    if usize::from(elements) == 0_usize {
        return Err(ScratchShrinkError::EmptyTree);
    }
    Ok(elements)
}

impl<I: Instruments, T: FileTrees> ParseMemory<T::File> for ParseMemoryService<'_, I, T> {
    fn check_multiplier<P>(
        &self,
        linked: &LanguageConnection<T::File>,
        sample: ParseMemorySample<'_>,
        peak_heap_bytes: P,
    ) -> Result<ParseMemoryReport, ParseMemoryError>
    where
        P: FnMut() -> HeapBytes,
    {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ParseMemoryService.check_multiplier)
            )),
            || check_parse_memory_multiplier(linked, self.trees.empty(), sample, peak_heap_bytes),
        )
    }

    fn check_scratch_high_water_shrink<L>(
        &self,
        linked: &LanguageConnection<T::File>,
        sample: ScratchShrinkSample<'_>,
        mut live_heap_bytes: L,
    ) -> Result<ScratchShrinkReport, ScratchShrinkError>
    where
        L: FnMut() -> HeapBytes,
    {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ParseMemoryService.check_scratch_high_water_shrink)
            )),
            || {
                let large_bytes = <&[u8]>::from(sample.large_source).len();
                if large_bytes < MIN_PARSE_MEMORY_SAMPLE_BYTES {
                    return Err(ScratchShrinkError::SampleTooSmall {
                        source_bytes: Count::from(large_bytes),
                        min_bytes: Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES),
                    });
                }
                if <&[u8]>::from(sample.tiny_source).is_empty() {
                    return Err(ScratchShrinkError::EmptyTinySample);
                }

                let mut reader = linked.walk().open();
                let _warmup = run_shrink_visit(
                    reader.as_mut(),
                    self.trees.empty(),
                    sample.path,
                    FileId::from(0_u32),
                    sample.tiny_source,
                )?;
                let baseline = usize::from(live_heap_bytes());

                let large_elements = run_shrink_visit(
                    reader.as_mut(),
                    self.trees.empty(),
                    sample.path,
                    FileId::from(1_u32),
                    sample.large_source,
                )?;
                let retained_after_large =
                    HeapBytes::from(usize::from(live_heap_bytes()).saturating_sub(baseline));

                let _tiny = run_shrink_visit(
                    reader.as_mut(),
                    self.trees.empty(),
                    sample.path,
                    FileId::from(2_u32),
                    sample.tiny_source,
                )?;
                let retained_after_tiny =
                    HeapBytes::from(usize::from(live_heap_bytes()).saturating_sub(baseline));

                let peak_retained = if retained_after_large > retained_after_tiny {
                    retained_after_large
                } else {
                    retained_after_tiny
                };
                if peak_retained > sample.max_retained_bytes {
                    return Err(ScratchShrinkError::RetainedExceeded {
                        large_source_bytes: Count::from(large_bytes),
                        retained_after_large,
                        retained_after_tiny,
                        max_retained_bytes: sample.max_retained_bytes,
                        retained_bytes: peak_retained,
                    });
                }

                Ok(ScratchShrinkReport {
                    large_source_bytes: Count::from(large_bytes),
                    large_elements,
                    retained_after_large,
                    retained_after_tiny,
                    max_retained_bytes: sample.max_retained_bytes,
                })
            },
        )
    }
}

/// Summary returned by one naming-routing walk check.
#[derive(Clone, Copy)]
struct ObservedWalk {
    /// Number of projected tree elements.
    elements: Count,
    /// Completeness reported by the adapter.
    completeness: FileCompleteness,
}

/// Verifies the C2 uniform `LanguageNaming` contract on `linked`:
/// 1. `recognizes(recognized_path) == Reads` and `recognizes(unrecognized_path) == Declines`.
/// 2. `recognized_path` produces identical element count and completeness under `Detected` and `Named`.
/// 3. `unrecognized_path` is refused with `WalkError::Unsupported` under `Detected`.
/// 4. `unrecognized_path` succeeds with a non-empty tree under `Named`.
///
/// # Errors
///
/// Returns [`NamingContractError`] if any routing or parity invariant fails.
pub fn check_naming_routing<Tree>(
    linked: &LanguageConnection<Tree>,
    mut tree: Tree,
    recognized_path: SourcePath<'_>,
    unrecognized_path: SourcePath<'_>,
    source: ByteSlice<'_>,
) -> Result<(), NamingContractError>
where
    Tree: TreeReadServicePort,
{
    if linked.walk().recognizes(recognized_path) != Recognition::Reads {
        return Err(NamingContractError::RecognizedPathDeclined);
    }
    if linked.walk().recognizes(unrecognized_path) != Recognition::Declines {
        return Err(NamingContractError::UnrecognizedPathAccepted);
    }

    let mut reader = linked.walk().open();
    let mut symbols = Symbols::default();

    let mut walk_with = |path: SourcePath<'_>,
                         file_id: FileId,
                         naming: LanguageNaming|
     -> Result<ObservedWalk, WalkError> {
        let mut observed = None;
        let visit = VisitRequest {
            request: WalkRequest {
                path,
                file: file_id,
                source,
                fields: FieldRequest::Unwanted,
            },
            naming,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader.visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            observed = Some(ObservedWalk {
                elements: file.tree.element_count(),
                completeness: file.completeness,
            });
        })?;
        observed.ok_or(WalkError::Unsupported)
    };

    let detected = walk_with(
        recognized_path,
        FileId::from(0_u32),
        LanguageNaming::Detected,
    )
    .map_err(NamingContractError::DetectedRecognizedFailed)?;
    if usize::from(detected.elements) == 0_usize {
        return Err(NamingContractError::EmptyTree);
    }

    let named = walk_with(recognized_path, FileId::from(1_u32), LanguageNaming::Named)
        .map_err(NamingContractError::NamedRecognizedFailed)?;
    if detected.elements != named.elements || detected.completeness != named.completeness {
        return Err(NamingContractError::DetectedVsNamedDiverged {
            detected_elements: detected.elements,
            named_elements: named.elements,
        });
    }

    require_refusal(
        walk_with(
            unrecognized_path,
            FileId::from(2_u32),
            LanguageNaming::Detected,
        )
        .err(),
    )?;

    let unrecognized_named = walk_with(
        unrecognized_path,
        FileId::from(3_u32),
        LanguageNaming::Named,
    )
    .map_err(NamingContractError::NamedUnrecognizedFailed)?;
    if usize::from(unrecognized_named.elements) == 0_usize {
        return Err(NamingContractError::EmptyTree);
    }

    Ok(())
}

/// Keep a broken worker distinct from an incorrect naming decision.
pub(super) fn require_refusal(error: Option<WalkError>) -> Result<(), NamingContractError> {
    match error {
        Some(WalkError::Unsupported) => Ok(()),
        Some(WalkError::WorkerMismatch) => Err(NamingContractError::DetectedUnrecognizedFailed(
            WalkError::WorkerMismatch,
        )),
        None | Some(WalkError::Library) => Err(NamingContractError::DetectedUnrecognizedNotRefused),
    }
}

/// Counting `RowWriter` verifying zero rows and zero partials are emitted.
#[derive(Default)]
struct CountingProjectSink {
    /// Total rows written across all catalog relations.
    rows: Count,
    /// Total partial reports written across all catalog relations.
    partials: Count,
}

/// Implements `Rows<R>` for `CountingProjectSink` across every catalog relation.
macro_rules! count_all_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::catalog::types::$row> for CountingProjectSink {
                fn write(&mut self, _: ::ryo_relations::catalog::types::$row) {
                    self.rows = Count::from(usize::from(self.rows).saturating_add(1_usize));
                }
                fn partial(&mut self, _: ReportText<'_>, _: Missing) {
                    self.partials = Count::from(usize::from(self.partials).saturating_add(1_usize));
                }
                fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) {
                    self.partials = Count::from(usize::from(self.partials).saturating_add(1_usize));
                }
            }
        )* )*
    };
}

ryo_relations::each_relation!(count_all_rows);

/// Verifies the uniform H1 (`wanted` gate) and H2 (static `per_file_support`) contracts on `linked`.
///
/// # Errors
///
/// Returns [`ProjectContractError`] if any H1/H2 contract invariant is violated.
pub fn check_project_wanted_gate(
    linked: &LanguageConnection<impl TreeReadServicePort>,
    broken_manifest: BrokenManifestProbe<'_>,
    expected_per_file: PerFileSupport,
) -> Result<(), ProjectContractError> {
    let actual = linked.project().per_file_support();
    if actual != expected_per_file {
        return Err(ProjectContractError::PerFileSupportMismatch {
            expected: expected_per_file,
            actual,
        });
    }

    let root = RootPath::from(String::new());
    let scope = ProjectSearchScope::Undeclared;
    let inventory = GivenProjectInventory::default();
    let observed = ObservedEntries::default();
    let manifests: Vec<ManifestFile> = match broken_manifest {
        BrokenManifestProbe::None => Vec::new(),
        BrokenManifestProbe::Broken { path, text } => {
            let text_str = String::from_utf8_lossy(<&[u8]>::from(text)).into_owned();
            vec![ManifestFile {
                path: FilePath::from(path.as_ref().to_owned()),
                text: ManifestText::from(text_str),
            }]
        }
    };
    let files: Vec<FilePath> = manifests
        .iter()
        .map(|manifest| manifest.path.clone())
        .collect();
    let wanted = [Relation::SyntaxTree];
    let request = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        search_scope: &scope,
        given_inventory: &inventory,
        observed_entries: &observed,
        manifests: &manifests,
        files: &files,
        notes: &[],
        wanted: &wanted,
    };

    let mut symbols = Symbols::default();
    let mut file_rows = ProjectFileRows::new();
    let outcome = linked.project().file_rows(
        &request,
        FileId::from(0_u32),
        &Bytes::default(),
        &observed,
        &mut symbols,
        &mut file_rows,
    );
    if expected_per_file == PerFileSupport::Unsupported {
        if !matches!(outcome, Err(ProjectError::Unsupported)) {
            return Err(ProjectContractError::UnsupportedFileRowsDidNotRefuse);
        }
    } else {
        let _resolved = outcome.map_err(ProjectContractError::UnrelatedProjectFailed)?;
        let mut file_sink = CountingProjectSink::default();
        file_rows.drain_into(&mut file_sink);
        if usize::from(file_sink.rows) != 0_usize || usize::from(file_sink.partials) != 0_usize {
            return Err(ProjectContractError::UnrelatedProjectEmittedOutput);
        }
    }

    for wanted_slice in [&wanted[..], &[][..]] {
        let probe = ProjectRequest {
            wanted: wanted_slice,
            ..request
        };
        let mut rows = ProjectFileRows::new();
        let resolved = linked
            .project()
            .project(&probe, &mut symbols, &mut rows)
            .map_err(ProjectContractError::UnrelatedProjectFailed)?;
        if !resolved.refused.is_empty() {
            return Err(ProjectContractError::UnrelatedProjectParsedManifest {
                refused_count: Count::from(resolved.refused.len()),
            });
        }
        let mut sink = CountingProjectSink::default();
        rows.drain_into(&mut sink);
        if usize::from(sink.rows) != 0_usize || usize::from(sink.partials) != 0_usize {
            return Err(ProjectContractError::UnrelatedProjectEmittedOutput);
        }
    }
    Ok(())
}

/// Verifies the uniform H3 syntax-rendering capability contract on `linked`.
///
/// # Errors
///
/// Returns [`RenderContractError`] if any H3 contract invariant is violated.
pub fn check_render_capability<Tree>(
    linked: &LanguageConnection<Tree>,
    mut tree: Tree,
    recognized_path: SourcePath<'_>,
    source: ByteSlice<'_>,
    expected_render: RenderSupport,
) -> Result<(), RenderContractError>
where
    Tree: TreeReadServicePort,
{
    let actual = linked.walk().render_support();
    if actual != expected_render {
        return Err(RenderContractError::RenderSupportMismatch {
            expected: expected_render,
            actual,
        });
    }

    let mut reader = linked.walk().open();
    let mut symbols = Symbols::default();
    let context = RenderContext::from(String::from(RENDER_PROBE_CONTEXT));
    let mut outcome: Option<Result<RenderOutcome, WalkError>> = None;
    let visit = VisitRequest {
        request: WalkRequest {
            path: recognized_path,
            file: FileId::from(0_u32),
            source,
            fields: FieldRequest::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    reader.visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
        outcome = Some(file.facts.render(
            RenderRequest {
                node: Position::from(0_u32),
                context: &context,
            },
            file.fact_words,
        ));
    })?;
    let Some(result) = outcome else {
        return Err(RenderContractError::NoVisit);
    };
    match expected_render {
        RenderSupport::Unsupported => match result {
            Ok(RenderOutcome::Unsupported(reason))
                if u8::from(reason) == UNRENDERED_LANGUAGE_REASON =>
            {
                Ok(())
            }
            Ok(_) | Err(_) => Err(RenderContractError::NonCanonicalUnsupportedOutcome),
        },
        RenderSupport::Supported => match result {
            Ok(_) => Ok(()),
            Err(err) => Err(RenderContractError::RenderProbeFailed(err)),
        },
    }
}
