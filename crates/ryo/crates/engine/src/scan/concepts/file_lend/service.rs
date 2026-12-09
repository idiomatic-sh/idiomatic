//! Constructed [`FileLendService`] driving `TypedReader::visit` delivery, no-lend host evaluation,
//! and scan measurement window closing.

use super::types::{SinkCallback, WorkerFile, WorkerFileParts};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::SinkEvent;
use crate::scan::concepts::evaluation::service::EvaluationService;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{FileAnswers, ScanCounters, ScanResult};
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::concepts::screening_pass::interface::ScreeningPass;
use crate::scan::errors::ScanError;
use crate::scan::interface::CrossFileSink;
use crate::scan::types::{
    BindingLayout, FileRead, ProjectNotes, ScanBinding, ScanCount, ScanFile, ScanPoint,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::{
    ByteSlice, FactSource, FieldRequest, NoteRequest, NumberedConsumer, NumberedFile,
    RelationNeeds, SymbolTable as _, SymbolTableService, Symbols, TypedReader, WalkRequest,
};
use ryo_operators::Run;
use ryo_table::{Count, TableError, Tables};
use ryo_tree::{Locate, Presence};

impl<'a, 's, S, L, H, P> WorkerFile<'a, 's, S, L, H, P>
where
    S: Tables,
{
    /// Constructs a [`WorkerFile`] for dispatch to a language worker.
    pub(crate) fn from_parts(parts: WorkerFileParts<'a, 's, S, L, H, P>) -> Self {
        Self::from(parts)
    }

    /// Consumes the [`WorkerFile`] into its borrowed parts for `visit_with`.
    pub(crate) fn into_parts(self) -> WorkerFileParts<'a, 's, S, L, H, P> {
        WorkerFileParts::from(self)
    }
}

/// Bridges `CrossFileSink` calls into the erased `WorkerFile` callback closure.
///
/// # Errors
///
/// Propagates any [`TableError`] returned by `CrossFileSink::carry`.
pub(crate) fn forward_sink<S, X>(
    cross_file: &mut X,
    event: SinkEvent<'_, '_, S>,
) -> Result<(), TableError>
where
    S: Tables,
    X: CrossFileSink<S>,
{
    match event {
        SinkEvent::Carry {
            source,
            buffers,
            file,
            tables,
        } => cross_file.carry(source, buffers, file, tables.iter().copied()),
        SinkEvent::Frontier {
            file,
            binding,
            request,
            part,
        } => {
            cross_file.frontier(file, binding, request, part);
            Ok(())
        }
        SinkEvent::Notes {
            file,
            language,
            notes,
        } => {
            cross_file.notes(file, language, notes);
            Ok(())
        }
        SinkEvent::Manifest { file, text } => {
            cross_file.manifest(file, text);
            Ok(())
        }
    }
}

/// Computes effective `NoteRequest` by unioning `file.project` with live layouts' `reads_in_visit`.
#[must_use = "Pass the effective NoteRequest into WalkRequest."]
pub(crate) fn effective_notes<P>(file: &ScanFile<'_, P>, bindings: &[ScanBinding]) -> NoteRequest
where
    P: ProjectTables,
{
    if matches!(file.project, ProjectNotes::Wanted { .. }) {
        return NoteRequest::Wanted;
    }
    for enabled in file.rules.rules {
        if let Some(spec) = bindings.get(usize::from(enabled.binding.0))
            && let BindingLayout::Selected(layout_idx) = spec.layout
            && let Some(project) = file.project_tables.get(usize::from(layout_idx))
            && project.reads_in_visit() == NoteRequest::Wanted
        {
            return NoteRequest::Wanted;
        }
    }
    NoteRequest::Unwanted
}

/// Concrete [`NumberedConsumer`] driving `EvaluationService::evaluate_file_body` inside a
/// `TypedReader::visit` lend.
struct VisitConsumer<'a, 's, Pass, Runner, I, S, L, H, P>
where
    S: Tables,
{
    /// Borrowed per-file evaluation service.
    eval: &'a EvaluationService<S, L, H, P, Pass, Runner, I>,
    /// File request being scanned.
    file: &'a ScanFile<'a, P>,
    /// Resolved file demand.
    demand: &'a FileDemand,
    /// Borrowed worker scratch.
    scratch: &'a mut ScanScratch<'s, S, L, H>,
    /// Destination findings buffer.
    findings: &'a mut FileAnswers<S>,
    /// Erased cross-file sink callback.
    sink: SinkCallback<'a, S>,
    /// Number of files delivered by the reader during this visit.
    delivered: Count,
    /// Evaluation result captured on delivery.
    result: Option<ScanResult>,
}

impl<Pass, Runner, I, S, L, H, P> NumberedConsumer
    for VisitConsumer<'_, '_, Pass, Runner, I, S, L, H, P>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables,
    Pass: ScreeningPass<S, L, H, P>,
    Runner: Run<S>,
    I: Instruments,
{
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, symbols: &mut Symbols)
    where
        F: FactSource,
    {
        self.delivered = Count::from(usize::from(self.delivered).saturating_add(1_usize));
        if usize::from(self.delivered) == 1_usize {
            self.result = Some(self.eval.evaluate_file_body(
                self.file,
                self.demand,
                Some(LentFile { file, symbols }),
                self.scratch,
                self.findings,
                self.sink,
            ));
        }
    }
}

/// Constructed sub-service owning per-file reader delivery and evaluation dispatch.
pub(crate) struct FileLendService<S, L, H, P, Pass, Runner, I> {
    /// Per-file evaluation child service.
    eval: EvaluationService<S, L, H, P, Pass, Runner, I>,
    /// Measuring adapter.
    instruments: I,
}

impl<S, L, H, P, Pass, Runner, I> core::fmt::Debug
    for FileLendService<S, L, H, P, Pass, Runner, I>
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(FileLendService))
            .finish_non_exhaustive()
    }
}

impl<S, L, H, P, Pass, Runner, I> FileLendService<S, L, H, P, Pass, Runner, I>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables,
    Pass: ScreeningPass<S, L, H, P>,
    Runner: Run<S>,
    I: Instruments,
{
    /// Constructs a [`FileLendService`] owning `pass`, `runner`, and `instruments`.
    #[must_use = "Store FileLendService inside ScanService."]
    pub(crate) fn new(pass: Pass, runner: Runner, instruments: I) -> Self {
        let eval = EvaluationService::new(pass, runner, instruments.clone());
        Self { eval, instruments }
    }

    /// Leaves `ScanPoint::Scan` with `ScanCount::RowsIn` and `ScanCount::RowsOut` counts.
    pub(crate) fn leave_scan_window(&self, start: I::Start, rules_in: Count, rules_out: Count) {
        let in_count = u64::try_from(usize::from(rules_in)).unwrap_or(u64::MAX);
        let out_count = u64::try_from(usize::from(rules_out)).unwrap_or(u64::MAX);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ScanCount::RowsIn.into(),
                    value: CountAmount::from(in_count),
                },
                MeasurementCount {
                    name: ScanCount::RowsOut.into(),
                    value: CountAmount::from(out_count),
                },
            ],
        );
    }

    /// Evaluates one file on the no-lend path (unclaimed, unavailable, or inactive language).
    pub(crate) fn evaluate_no_lend(
        &self,
        file: &ScanFile<'_, P>,
        demand: &FileDemand,
        scratch: &mut ScanScratch<'_, S, L, H>,
        findings: &mut FileAnswers<S>,
        sink: SinkCallback<'_, S>,
    ) -> ScanResult {
        // ignore: idiomatic.arch/no-dyn-trait - uninhabited type argument for FileLend::NotLent when calling ScreeningPass::pass<F: FactSource + ?Sized>
        self.eval
            .evaluate_file_body::<dyn FactSource>(file, demand, None, scratch, findings, sink)
    }

    /// Drives one claimed [`WorkerFile`] through the worker's retained [`TypedReader`].
    pub(crate) fn visit_with_reader<R>(
        &self,
        worker_file: WorkerFile<'_, '_, S, L, H, P>,
        reader: &mut R,
    ) -> ScanResult
    where
        R: TypedReader,
    {
        let read_start = self.instruments.enter(ScanPoint::ScanReadParse.into());
        let parts = worker_file.into_parts();
        let Some(core) = parts.scratch.core_mut() else {
            self.instruments.leave(read_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Ok(()),
            };
        };
        let demand = parts.demand;
        let source_bytes: &[u8] = match parts.file.read {
            FileRead::Available { bytes, .. } => bytes.into(),
            FileRead::Missing(_) | FileRead::Unreadable(_) => &[],
        };
        let notes = effective_notes(&parts.file, core.shared.state().bindings);
        let fields = if demand.needs_fields == Presence::Present {
            FieldRequest::Wanted
        } else {
            FieldRequest::Unwanted
        };
        let request = WalkRequest {
            path: parts.file.path,
            file: parts.file.file,
            source: ByteSlice::from(source_bytes),
            naming: parts.file.naming,
            notes,
            fields,
        };
        let mut tree = std::mem::take(&mut core.visit_tree);
        let mut symbols = std::mem::take(&mut core.visit_symbols);

        let mut consumer = VisitConsumer {
            eval: &self.eval,
            file: &parts.file,
            demand: &demand,
            scratch: parts.scratch,
            findings: parts.findings,
            sink: parts.sink,
            delivered: Count::from(0_usize),
            result: None,
        };
        let visit_res = reader.visit(
            request,
            RelationNeeds(&demand.relations),
            &demand.named,
            parts.file.observe,
            &mut tree,
            &mut symbols,
            &mut consumer,
        );
        let delivered = usize::from(consumer.delivered);
        let eval_result = consumer.result;

        let clear_start = self.instruments.enter(ScanPoint::ScanClear.into());
        // ignore: idiomatic.arch/no-concrete-collaborator-in-core - ryo_language::Symbols has no inherent clear method and ScanEnv does not inject SymbolTable per engine/api.txt
        SymbolTableService.clear_symbols(&mut symbols);
        if let Some(core_back) = parts.scratch.core_mut() {
            core_back.visit_tree = tree;
            core_back.visit_symbols = symbols;
        }
        self.instruments.leave(clear_start, &[]);
        self.instruments.leave(read_start, &[]);

        if let Err(walk_err) = visit_res {
            let counters = match eval_result {
                Some(res) => res.counters,
                None => ScanCounters::default(),
            };
            return ScanResult {
                counters,
                status: Err(ScanError::Walk(walk_err)),
            };
        }
        if delivered != 1_usize {
            let counters = match eval_result {
                Some(res) => res.counters,
                None => ScanCounters::default(),
            };
            return ScanResult {
                counters,
                status: Err(ScanError::NotDelivered),
            };
        }
        match eval_result {
            Some(res) => res,
            None => ScanResult {
                counters: ScanCounters::default(),
                status: Err(ScanError::NotDelivered),
            },
        }
    }
}
