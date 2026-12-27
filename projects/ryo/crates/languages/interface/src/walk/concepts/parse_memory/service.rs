//! Uniform syntax-only parse-memory multiplier contract check shared by every language adapter.
use super::constants::{MIN_PARSE_MEMORY_SAMPLE_BYTES, RENDER_PROBE_CONTEXT};
use super::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
use super::interface::ParseMemoryServicePort;
use super::types::ParseMemoryMultiplier;
use super::types::{
    BrokenManifestProbe, HeapBytes, HeapReading, ObservedWalk, ParseMemoryReport,
    ParseMemorySample, ProbeDelivery, ProbePublication, ProbeState, Reading, ScratchShrinkReport,
    ScratchShrinkSample,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{
    ByteSlice, Bytes, FilePath, GivenProjectInventory, ObservedEntries, ProjectSearchScope,
    Repository, RootPath, SourcePath,
};
use crate::connection::concepts::manifest::types::{
    ManifestFile, ManifestText, PerFileSupport, ProjectRequest,
};
use crate::connection::concepts::project_rows::types::{Delivery, ProjectFileRows};
use crate::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use crate::connection::constants::UNRENDERED_LANGUAGE_REASON;
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::LanguageConnection;
use crate::connection::types::{
    FieldRequest, FillCompleteness, FillDemand, LanguageNaming, NoteRequest, Recognition,
    RenderSupport, VisitRequest, WalkRequest, WordRequest,
};
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::hint;
use instrumentation::{Instruments, PointName};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::rows::types::{RenderContext, RenderOutcome, RenderRequest};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::FileSummary;

use crate::connection::concepts::facts::interface::FileFactsServicePort;
use crate::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _,
};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use crate::project::concepts::linked::interface::LinkedServicePort;
/// Checks syntax-only parse budgets on one registration and handles its file delivery sessions.
pub(super) struct ParseMemoryService<S> {
    /// Probe configuration/accumulators or per-file delivery bindings.
    state: S,
}

impl<'a, I: Instruments, W, P, H> ParseMemoryService<ProbeState<'a, I, W, P, H>> {
    /// Keep the registration and heap sampler together throughout a check.
    pub(super) fn new(instruments: I, linked: &'a LanguageConnection<W, P>, heap: H) -> Self {
        Self {
            state: ProbeState {
                instruments,
                linked,
                heap,
                reading: Reading::Seen,
                observed: ProbePublication::Pending,
                fills: FillCompleteness::Complete,
                during: HeapBytes::from(0_usize),
                outcome: ProbePublication::Pending,
            },
        }
    }
}
impl From<&ParseMemoryReport> for HeapBytes {
    /// Returns the hard peak-heap byte budget (`source_bytes * max_multiplier`).
    fn from(report: &ParseMemoryReport) -> Self {
        let source = usize::from(report.source_bytes);
        let mult = usize::try_from(u32::from(report.max_multiplier)).unwrap_or(usize::MAX);
        HeapBytes::from(source.saturating_mul(mult))
    }
}
impl From<&ParseMemoryReport> for Count {
    /// Returns the observed `peak_heap_bytes / source_bytes` ratio in integer hundredths
    /// (for example `1425` represents `14.25x`).
    fn from(report: &ParseMemoryReport) -> Self {
        let source = usize::from(report.source_bytes);
        let peak = usize::from(report.peak_heap_bytes);
        if source == 0_usize {
            return Count::from(0_usize);
        }
        Count::from(peak.saturating_mul(100_usize) / source)
    }
}

impl<
    I: Instruments,
    W: WalkEngineServicePort,
    P: LinkedServicePort,
    H: FnMut(HeapReading) -> HeapBytes,
> ParseMemoryServicePort for ParseMemoryService<ProbeState<'_, I, W, P, H>>
{
    fn check_multiplier(
        &mut self,
        sample: ParseMemorySample<'_>,
    ) -> Result<ParseMemoryReport, ParseMemoryError> {
        self.state.instruments.clone().measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ParseMemoryService.check_multiplier)
            )),
            || {
                let source_bytes = <&[u8]>::from(sample.source).len();
                if source_bytes < MIN_PARSE_MEMORY_SAMPLE_BYTES {
                    return Err(ParseMemoryError::SampleTooSmall {
                        source_bytes: Count::from(source_bytes),
                        min_bytes: Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES),
                    });
                }

                let mut reader = self.state.linked.as_ref().walk.open();
                let mut symbols = Symbols::empty();
                let visit = VisitRequest {
                    request: WalkRequest {
                        path: sample.path,
                        file: FileId::from(0_u32),
                        source: sample.source,
                        fields: FieldRequest::Unwanted,
                        fills: FillDemand::Unwanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Unwanted,
                };

                self.state.reading = Reading::Peak;
                self.state.observed = ProbePublication::Pending;
                <W::Reader<'_> as NumberedReader>::Session::from((&mut reader, &mut *self))
                    .visit(visit, &mut symbols)?;
                let ProbePublication::Published(observed) = self.state.observed else {
                    return Err(ParseMemoryError::EmptyTree);
                };
                let elements = observed.elements;
                let syntax = observed.completeness.syntax;
                let fills = self.state.fills;
                let peak_during = self.state.during;
                let peak_after = (self.state.heap)(HeapReading::Peak);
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
                let budget = HeapBytes::from(&report);
                if peak > budget {
                    return Err(ParseMemoryError::MultiplierExceeded {
                        source_bytes: report.source_bytes,
                        peak_heap_bytes: peak,
                        max_multiplier: sample.max_multiplier,
                        budget_bytes: budget,
                    });
                }

                Ok(report)
            },
        )
    }
    fn check_scratch_high_water_shrink(
        &mut self,
        sample: ScratchShrinkSample<'_>,
    ) -> Result<ScratchShrinkReport, ScratchShrinkError> {
        self.state.instruments.clone().measure_leaf(
            PointName::from(concat!(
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

                let mut reader = self.state.linked.as_ref().walk.open();
                let mut run_shrink_visit =
                    |path: SourcePath<'_>,
                     file_id: FileId,
                     source: ByteSlice<'_>|
                     -> Result<RetainedVisit, ScratchShrinkError> {
                        let mut symbols = Symbols::empty();
                        let visit = VisitRequest {
                            request: WalkRequest {
                                path,
                                file: file_id,
                                source,
                                fields: FieldRequest::Wanted,
                                fills: FillDemand::Unwanted,
                            },
                            naming: LanguageNaming::Detected,
                            notes: NoteRequest::Wanted,
                            words: WordRequest::Wanted,
                        };
                        self.state.reading = Reading::Seen;
                        self.state.observed = ProbePublication::Pending;
                        <W::Reader<'_> as NumberedReader>::Session::from((&mut reader, &mut *self))
                            .visit(visit, &mut symbols)?;
                        let elements = match self.state.observed {
                            ProbePublication::Published(seen) => seen.elements,
                            ProbePublication::Pending => Count::from(0_usize),
                        };
                        reader.release_tree();
                        if usize::from(elements) == 0_usize {
                            return Err(ScratchShrinkError::EmptyTree);
                        }
                        drop(symbols);
                        Ok(RetainedVisit {
                            elements,
                            heap: (self.state.heap)(HeapReading::Live),
                        })
                    };
                let warmup =
                    run_shrink_visit(sample.path, FileId::from(0_u32), sample.tiny_source)?;

                let large =
                    run_shrink_visit(sample.path, FileId::from(1_u32), sample.large_source)?;
                let retained_after_large = HeapBytes::from(
                    usize::from(large.heap).saturating_sub(usize::from(warmup.heap)),
                );

                let tiny = run_shrink_visit(sample.path, FileId::from(2_u32), sample.tiny_source)?;
                let retained_after_tiny = HeapBytes::from(
                    usize::from(tiny.heap).saturating_sub(usize::from(warmup.heap)),
                );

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
                    large_elements: large.elements,
                    retained_after_large,
                    retained_after_tiny,
                    max_retained_bytes: sample.max_retained_bytes,
                })
            },
        )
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
    fn check_naming_routing(
        &mut self,
        recognized_path: SourcePath<'_>,
        unrecognized_path: SourcePath<'_>,
        source: ByteSlice<'_>,
    ) -> Result<(), NamingContractError> {
        if self.state.linked.as_ref().walk.recognizes(recognized_path) != Recognition::Reads {
            return Err(NamingContractError::RecognizedPathDeclined);
        }
        if self
            .state
            .linked
            .as_ref()
            .walk
            .recognizes(unrecognized_path)
            != Recognition::Declines
        {
            return Err(NamingContractError::UnrecognizedPathAccepted);
        }

        let mut reader = self.state.linked.as_ref().walk.open();
        let mut symbols = Symbols::empty();

        let mut walk_with = |path: SourcePath<'_>,
                             file_id: FileId,
                             naming: LanguageNaming|
         -> Result<ObservedWalk, WalkError> {
            self.state.reading = Reading::Seen;
            self.state.observed = ProbePublication::Pending;
            let visit = VisitRequest {
                request: WalkRequest {
                    path,
                    file: file_id,
                    source,
                    fields: FieldRequest::Unwanted,
                    fills: FillDemand::Unwanted,
                },
                naming,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Unwanted,
            };
            <W::Reader<'_> as NumberedReader>::Session::from((&mut reader, &mut *self))
                .visit(visit, &mut symbols)?;
            match self.state.observed {
                ProbePublication::Published(value) => Ok(value),
                ProbePublication::Pending => Err(WalkError::Unsupported),
            }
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
            .map(|_| ()),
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

    /// Verifies the uniform H1 (`wanted` gate) and H2 (static `per_file_support`) contracts on `linked`.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectContractError`] if any H1/H2 contract invariant is violated.
    fn check_project_wanted_gate(
        &mut self,
        broken_manifest: BrokenManifestProbe<'_>,
        expected_per_file: PerFileSupport,
    ) -> Result<(), ProjectContractError> {
        let actual = self.state.linked.as_ref().project.per_file_support();
        if actual != expected_per_file {
            return Err(ProjectContractError::PerFileSupportMismatch {
                expected: expected_per_file,
                actual,
            });
        }

        let root = RootPath::from(String::new());
        let scope = ProjectSearchScope::Undeclared;
        let inventory = GivenProjectInventory::empty();
        let observed = ObservedEntries::empty();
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

        let mut symbols = Symbols::empty();
        let mut file_rows = ProjectFileRows::empty();
        let outcome = self.state.linked.as_ref().project.file_rows(
            &request,
            FileId::from(0_u32),
            &Bytes::empty(),
            &observed,
            crate::connection::concepts::project_rows::types::ProjectOutput {
                symbols: &mut symbols,
                rows: &mut file_rows,
            },
        );
        if expected_per_file == PerFileSupport::Unsupported {
            if !matches!(outcome, Err(ProjectError::Unsupported)) {
                return Err(ProjectContractError::UnsupportedFileRowsDidNotRefuse);
            }
        } else {
            let resolved = outcome.map_err(ProjectContractError::UnrelatedProjectFailed)?;
            if !resolved.refused.is_empty() {
                return Err(ProjectContractError::UnrelatedProjectParsedManifest {
                    refused_count: Count::from(resolved.refused.len()),
                });
            }
            let mut file_sink = CountingProjectSink::empty();
            let Delivery = Delivery::from((&mut file_rows, &mut file_sink));
            if usize::from(file_sink.rows) != 0_usize || usize::from(file_sink.partials) != 0_usize
            {
                return Err(ProjectContractError::UnrelatedProjectEmittedOutput);
            }
        }

        for wanted_slice in [&wanted[..], &[][..]] {
            let probe = ProjectRequest {
                wanted: wanted_slice,
                ..request
            };
            let mut rows = ProjectFileRows::empty();
            let resolved = self
                .state
                .linked
                .as_ref()
                .project
                .project(
                    &probe,
                    crate::connection::concepts::project_rows::types::ProjectOutput {
                        symbols: &mut symbols,
                        rows: &mut rows,
                    },
                )
                .map_err(ProjectContractError::UnrelatedProjectFailed)?;
            if !resolved.refused.is_empty() {
                return Err(ProjectContractError::UnrelatedProjectParsedManifest {
                    refused_count: Count::from(resolved.refused.len()),
                });
            }
            let mut sink = CountingProjectSink::empty();
            let Delivery = Delivery::from((&mut rows, &mut sink));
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
    fn check_render_capability(
        &mut self,
        recognized_path: SourcePath<'_>,
        source: ByteSlice<'_>,
        expected_render: RenderSupport,
    ) -> Result<(), RenderContractError> {
        let actual = self.state.linked.as_ref().walk.render_support();
        if actual != expected_render {
            return Err(RenderContractError::RenderSupportMismatch {
                expected: expected_render,
                actual,
            });
        }

        let mut reader = self.state.linked.as_ref().walk.open();
        let mut symbols = Symbols::empty();
        let context = RenderContext::from(String::from(RENDER_PROBE_CONTEXT));
        self.state.reading = Reading::Render(context);
        self.state.outcome = ProbePublication::Pending;
        let visit = VisitRequest {
            request: WalkRequest {
                path: recognized_path,
                file: FileId::from(0_u32),
                source,
                fields: FieldRequest::Unwanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        <W::Reader<'_> as NumberedReader>::Session::from((&mut reader, &mut *self))
            .visit(visit, &mut symbols)?;
        let ProbePublication::Published(result) =
            core::mem::replace(&mut self.state.outcome, ProbePublication::Pending)
        else {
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
}
/// Keep a broken worker distinct from an incorrect naming decision.
fn require_refusal(error: Result<(), WalkError>) -> Result<(), NamingContractError> {
    match error {
        Err(WalkError::Unsupported) => Ok(()),
        Err(WalkError::WorkerMismatch) => Err(NamingContractError::DetectedUnrecognizedFailed(
            WalkError::WorkerMismatch,
        )),
        Ok(()) | Err(WalkError::Library | WalkError::Rejected) => {
            Err(NamingContractError::DetectedUnrecognizedNotRefused)
        }
    }
}

/// Counting `RowWriter` verifying zero rows and zero partials are emitted.
struct CountingProjectSink {
    /// Total rows written across all catalog relations.
    rows: Count,
    /// Total partial reports written across all catalog relations.
    partials: Count,
}

impl CountingProjectSink {
    /// Create a zeroed counting sink.
    const fn empty() -> Self {
        Self {
            rows: Count::ZERO,
            partials: Count::ZERO,
        }
    }
}

/// Implements `Rows<R>` for `CountingProjectSink` across every catalog relation.
macro_rules! count_all_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::catalog::schema::$row> for CountingProjectSink {
                fn write(&mut self, _: ::ryo_relations::catalog::schema::$row) {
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

#[cfg(test)]
pub(super) fn refusal(error: Result<(), WalkError>) -> Result<(), NamingContractError> {
    require_refusal(error)
}

impl<I: Instruments, W, P, H: FnMut(HeapReading) -> HeapBytes> NumberedConsumerServicePort
    for ParseMemoryService<ProbeState<'_, I, W, P, H>>
{
    type Session<'a, F>
        = ParseMemoryService<ProbeDelivery<'a, Self, F>>
    where
        Self: 'a,
        F: FileFactsServicePort + 'a;
}
impl<'a, S, F> From<(&'a mut S, &'a mut F)> for ParseMemoryService<ProbeDelivery<'a, S, F>> {
    fn from((probe, facts): (&'a mut S, &'a mut F)) -> Self {
        Self {
            state: ProbeDelivery { probe, facts },
        }
    }
}
impl<I: Instruments, W, P, H: FnMut(HeapReading) -> HeapBytes, F: FileFactsServicePort>
    ConsumeServicePort
    for ParseMemoryService<ProbeDelivery<'_, ParseMemoryService<ProbeState<'_, I, W, P, H>>, F>>
{
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        let ProbeDelivery { probe, facts } = self.state;
        let state = &mut probe.state;
        state.instruments.clone().measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ParseMemoryService.consume)
            )),
            || {
                let live_symbols = hint::black_box(symbols);
                debug_assert_eq!(
                    live_symbols.0.start.len(),
                    live_symbols.0.end.len(),
                    "symbol spans must remain balanced"
                );
                state.observed = ProbePublication::Published(ObservedWalk {
                    elements: FileSummary::from(hint::black_box(file.tree)).elements,
                    completeness: file.completeness,
                });
                match &state.reading {
                    Reading::Peak => {
                        state.fills = facts.fills_are_complete();
                        let tree = hint::black_box(file.tree);
                        debug_assert_eq!(
                            FileSummary::from(tree).elements,
                            FileSummary::from(file.tree).elements,
                            "borrowed tree must stay live until peak heap sample"
                        );
                        state.during = (state.heap)(HeapReading::Peak);
                    }
                    Reading::Seen => {
                        let notes = hint::black_box(file.notes);
                        let words = hint::black_box(file.words);
                        debug_assert_eq!(
                            notes.as_ref().len(),
                            file.notes.as_ref().len(),
                            "borrowed notes must stay live during delivery"
                        );
                        debug_assert_eq!(
                            words.as_ref().len(),
                            file.words.as_ref().len(),
                            "borrowed words must stay live during delivery"
                        );
                    }
                    Reading::Render(context) => {
                        state.outcome = ProbePublication::Published(facts.render(
                            RenderRequest {
                                node: Position::from(0_u32),
                                context,
                            },
                            file.fact_words,
                        ));
                    }
                }
            },
        );
    }
}

/// Storage still live after the file has been released.
struct RetainedVisit {
    /// Number of elements in the last file.
    elements: Count,
    /// Retained worker bytes.
    heap: HeapBytes,
}

impl Display for HeapBytes {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{} bytes", usize::from(*self))
    }
}

impl Display for ParseMemoryMultiplier {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}x", u32::from(*self))
    }
}
