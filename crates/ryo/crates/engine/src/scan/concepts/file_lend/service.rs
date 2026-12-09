//! Typed-reader delivery driver (`visit_with_reader`) and `NumberedConsumer` adapter.

use super::types::{SinkCallback, WorkerFile};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::SinkEvent;
use crate::scan::concepts::evaluation::service::evaluate_file_body;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::schema::resolve_file_demand;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{FileAnswers, ScanCounters, ScanResult};
use crate::scan::concepts::rule_eval::service::{EvalServices, LentFile};
use crate::scan::concepts::screening_pass::interface::ScreeningPass;
use crate::scan::constants::{EXECUTE_SCAN_CLEAR, EXECUTE_SCAN_READ_PARSE, ROWS_IN, ROWS_OUT};
use crate::scan::errors::ScanError;
use crate::scan::interface::CrossFileSink;
use crate::scan::types::{BindingLayout, FileRead, ProjectNotes, ScanBinding, ScanFile};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::{
    ByteSlice, FactSource, FieldRequest, NoteRequest, NumberedConsumer, NumberedFile,
    RelationNeeds, SymbolTable as _, SymbolTableService, Symbols, TypedReader, WalkRequest,
};
use ryo_operators::Run;
use ryo_relations::Catalog;
use ryo_table::{Count, TableError, Tables};
use ryo_tree::{Locate, Presence};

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

/// Leaves `EXECUTE_SCAN` with `ROWS_IN` and `ROWS_OUT` counts.
pub(crate) fn leave_scan_window<I>(
    instruments: &I,
    start: I::Start,
    rules_in: Count,
    rules_out: Count,
) where
    I: Instruments,
{
    let in_count = u64::try_from(usize::from(rules_in)).unwrap_or(u64::MAX);
    let out_count = u64::try_from(usize::from(rules_out)).unwrap_or(u64::MAX);
    instruments.leave(
        start,
        &[
            MeasurementCount {
                name: ROWS_IN,
                value: CountAmount::from(in_count),
            },
            MeasurementCount {
                name: ROWS_OUT,
                value: CountAmount::from(out_count),
            },
        ],
    );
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

/// Concrete [`NumberedConsumer`] driving `evaluate_file_body` inside a `TypedReader::visit` lend.
struct VisitConsumer<'a, 's, Pass, Runner, Cat, Inst, S, L, H, P>
where
    S: Tables,
    L: Locate,
{
    /// Borrowed evaluation collaborators.
    services: EvalServices<'a, Pass, Runner, Cat, Inst>,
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

impl<Pass, Runner, Cat, Inst, S, L, H, P> NumberedConsumer
    for VisitConsumer<'_, '_, Pass, Runner, Cat, Inst, S, L, H, P>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables,
    Pass: ScreeningPass<S, L, H, P>,
    Runner: Run<S>,
    Cat: Catalog,
    Inst: Instruments,
{
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, symbols: &mut Symbols)
    where
        F: FactSource,
    {
        self.delivered = Count::from(usize::from(self.delivered).saturating_add(1_usize));
        if usize::from(self.delivered) == 1_usize {
            self.result = Some(evaluate_file_body(
                self.services,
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

/// Drives one claimed [`WorkerFile`] through the worker's retained [`TypedReader`].
pub(crate) fn visit_with_reader<Pass, Runner, Cat, Inst, S, L, H, P, R>(
    worker_file: WorkerFile<'_, '_, S, L, H, P>,
    services: EvalServices<'_, Pass, Runner, Cat, Inst>,
    reader: &mut R,
) -> ScanResult
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables,
    Pass: ScreeningPass<S, L, H, P>,
    Runner: Run<S>,
    Cat: Catalog,
    Inst: Instruments,
    R: TypedReader,
{
    let read_start = services.instruments.enter(EXECUTE_SCAN_READ_PARSE);
    let parts = worker_file.into_parts();
    let Some(core) = parts.scratch.core_mut() else {
        services.instruments.leave(read_start, &[]);
        return ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        };
    };
    let demand = resolve_file_demand(core, parts.file.language, parts.file.rules);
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
        services,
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

    let clear_start = services.instruments.enter(EXECUTE_SCAN_CLEAR);
    SymbolTableService.clear_symbols(&mut symbols);
    if let Some(core_back) = parts.scratch.core_mut() {
        core_back.visit_tree = tree;
        core_back.visit_symbols = symbols;
    }
    services.instruments.leave(clear_start, &[]);
    services.instruments.leave(read_start, &[]);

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
        return ScanResult {
            counters: ScanCounters::default(),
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
