//! Constructed [`FileLendService`] driving `TypedReader::visit` delivery, no-lend host evaluation,
//! and scan measurement window closing.
use super::interface::FileLendServicePort;
use super::types::VisitConsumer;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::evaluation::interface::EvaluationServicePort;
use crate::scan::concepts::evaluation::types::WorkerFile;
use crate::scan::concepts::fact_access::service::BoundFacts;
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::types::ScanScratch;
use crate::scan::concepts::outcomes::types::{ScanCounters, ScanResult};
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::errors::ScanError;
use crate::scan::interface::CrossFileSink;
use crate::scan::types::{BindingLayout, FileRead, ProjectNotes, ScanBinding, ScanFile, ScanPoint};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_language::{
    ByteSlice, FactSource, FieldRequest, FileProject, NoteRequest, NumberedConsumer, NumberedFile,
    SymbolTable, Symbols, TypedReader, VisitRequest, WalkRequest, WordRequest,
};
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::Presence;

/// Computes effective `NoteRequest` by unioning `file.project` with live layouts' `reads_in_visit`.
#[must_use = "Pass the effective NoteRequest into WalkRequest."]
pub(super) fn effective_notes<P, O, I>(
    file: &ScanFile<'_, P, O>,
    bindings: &[ScanBinding],
) -> NoteRequest
where
    P: ProjectTables<I>,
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

impl<Eval, I, S, L, H, P, O, X> NumberedConsumer
    for VisitConsumer<'_, '_, Eval, I, S, L, H, P, O, X>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables<I>,
    O: FileProject,
    Eval: EvaluationServicePort<S, I>,
    I: Instruments,
    X: CrossFileSink<S, I>,
{
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        self.delivered = Count::from(usize::from(self.delivered).saturating_add(1_usize));
        if let Some(worker) = self.worker.take() {
            let mut facts = BoundFacts::new(file.facts, self.instruments);
            let lent = LentFile {
                tree: file.tree,
                words: file.words,
                fact_words: file.fact_words,
                named_words: file.named_words,
                fields: file.fields,
                completeness: file.completeness,
                notes: file.notes,
                facts: &mut facts,
                symbols,
            };
            self.result = Some(self.eval.evaluate_file_body(worker, Some(lent)));
        }
    }
}

/// Constructed sub-service owning per-file reader delivery and evaluation dispatch.
pub(super) struct FileLendService<Eval, Sym, I> {
    /// Per-file evaluation child service.
    eval: Eval,
    /// Language symbol table collaborator for clearing per-visit arenas.
    symbols: Sym,
    /// Measuring adapter.
    instruments: I,
}

impl<Eval, Sym, I> Debug for FileLendService<Eval, Sym, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileLendService))
            .finish_non_exhaustive()
    }
}

impl<Eval, Sym, I> FileLendService<Eval, Sym, I>
where
    Sym: SymbolTable,
    I: Instruments,
{
    /// Constructs a [`FileLendService`] owning `eval`, `symbols`, and `instruments`.
    #[must_use = "Store FileLendService inside ScanService."]
    pub(super) fn new(eval: Eval, symbols: Sym, instruments: I) -> Self {
        Self {
            eval,
            symbols,
            instruments,
        }
    }
}

/// Request grammar fields only for files with an active field projection.
fn field_request(needs_fields: Presence) -> FieldRequest {
    match needs_fields {
        Presence::Present => FieldRequest::Wanted,
        Presence::Absent => FieldRequest::Unwanted,
    }
}

/// Returns the reader's reusable buffers on every exit, including unwinding.
struct VisitBuffers<'a, 's, S: Tables, L, H, I, Sym: SymbolTable> {
    /// Per-visit symbol storage lent to the reader.
    symbols: Symbols,
    /// The worker's symbol table operations.
    table: &'a Sym,
    /// Release oversized arenas even if the reader aborts the visit.
    source_len: Count,
    /// The scratch state used by the file consumer.
    scratch: &'a mut ScanScratch<'s, S, L, H, (), I>,
}
impl<S: Tables, L, H, I, Sym: SymbolTable> Drop for VisitBuffers<'_, '_, S, L, H, I, Sym> {
    fn drop(&mut self) {
        if let Some(core) = self.scratch.core_mut() {
            let mut symbols = std::mem::take(&mut self.symbols);
            self.table.clear_symbols(&mut symbols);
            if usize::from(self.source_len)
                <= crate::scan::constants::LARGE_FILE_SYMBOLS_SHRINK_BYTES
            {
                core.visit_symbols = symbols;
            }
        }
    }
}

/// Request projected token words only when a selected binding needs them.
fn word_request(needs_words: Presence) -> WordRequest {
    match needs_words {
        Presence::Present => WordRequest::Wanted,
        Presence::Absent => WordRequest::Unwanted,
    }
}

impl<S, Eval, Sym, I> FileLendServicePort<S, I> for FileLendService<Eval, Sym, I>
where
    Eval: EvaluationServicePort<S, I>,
    Sym: SymbolTable + Send + Sync,
    S: Tables,
    I: Instruments,
{
    fn evaluate_no_lend<L, H, P, O>(
        &self,
        worker: WorkerFile<'_, '_, S, L, H, P, O, I, impl CrossFileSink<S, I>>,
    ) -> ScanResult
    where
        L: Locate,
        P: ProjectTables<I>,
        O: FileProject,
    {
        self.eval
            .evaluate_file_body::<L, H, P, O, NoFactSource>(worker, None)
    }
    fn visit_with_reader<L, H, P, O, R>(
        &self,
        worker_file: WorkerFile<'_, '_, S, L, H, P, O, I, impl CrossFileSink<S, I>>,
        reader: &mut R,
    ) -> ScanResult
    where
        L: Locate,
        H: HostTables,
        P: ProjectTables<I>,
        O: FileProject,
        R: TypedReader,
    {
        let read_start = self.instruments.enter(ScanPoint::ScanReadParse.into());
        let WorkerFile {
            file,
            demand,
            scratch,
            findings,
            sink,
        } = worker_file;
        let Some(core) = scratch.core_mut() else {
            self.instruments.leave(read_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Err(ScanError::NotDelivered),
            };
        };
        let source_bytes: &[u8] = match file.read {
            FileRead::Available { bytes, .. } => bytes.into(),
            FileRead::Missing(_) | FileRead::Unreadable(_) => &[],
        };
        let notes = effective_notes::<_, _, I>(&file, core.shared.state().bindings);
        let request = WalkRequest {
            path: file.path,
            file: file.file,
            source: ByteSlice::from(source_bytes),
            fields: field_request(demand.needs_fields),
        };
        let worker_symbols = std::mem::take(&mut core.visit_symbols);
        let mut loan = VisitBuffers {
            symbols: worker_symbols,
            table: &self.symbols,
            source_len: Count::from(source_bytes.len()),
            scratch,
        };
        let symbols = &mut loan.symbols;
        let findings_before = findings.rules.len();
        let mut consumer = VisitConsumer {
            instruments: &self.instruments,
            eval: &self.eval,
            worker: Some(WorkerFile {
                file,
                demand,
                scratch: loan.scratch,
                findings,
                sink,
            }),
            delivered: Count::from(0_usize),
            result: None,
        };
        let visit_res = reader.visit(
            VisitRequest {
                request,
                naming: file.naming,
                notes,
                words: word_request(demand.needs_words),
            },
            symbols,
            &mut consumer,
        );
        let delivered = usize::from(consumer.delivered);
        let eval_result = consumer.result;

        let clear_start = self.instruments.enter(ScanPoint::ScanClear.into());
        drop(loan);
        self.instruments.leave(clear_start, &[]);
        self.instruments.leave(read_start, &[]);

        let error = match (visit_res, delivered) {
            (Err(error), _) => ScanError::Walk(error),
            (Ok(()), 1) => {
                if let Some(result) = eval_result {
                    return result;
                }
                ScanError::NotDelivered
            }
            (Ok(()), _) => ScanError::NotDelivered,
        };
        findings.rules.truncate(findings_before);
        ScanResult {
            counters: eval_result.map_or_else(ScanCounters::default, |result| result.counters),
            status: Err(error),
        }
    }
}
