//! Constructed [`FileLendService`] driving `TypedReader::visit` delivery, no-lend host evaluation,
//! and scan measurement window closing.

use super::types::{VisitConsumer, WorkerFile};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::evaluation::service::EvaluationService;
use crate::scan::concepts::fact_access::service::BoundFacts;
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{FileAnswers, ScanCounters, ScanResult};
use crate::scan::concepts::rule_eval::interface::NodeFactoryServicePort;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::concepts::screening_pass::interface::ScreeningPass;
use crate::scan::errors::ScanError;
use crate::scan::interface::CrossFileSink;
use crate::scan::types::{
    BindingLayout, FileRead, ProjectNotes, ScanBinding, ScanCount, ScanFile, ScanPoint,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::{
    ByteSlice, FactSource, FieldRequest, FileProject, NoteRequest, NumberedConsumer, NumberedFile,
    SymbolTable, Symbols, TypedReader, VisitRequest, WalkRequest, WordRequest,
};
use ryo_table::{table::types::Count, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::{locate::interface::LocateServicePort as Locate, tree_read::types::Presence};

/// Computes effective `NoteRequest` by unioning `file.project` with live layouts' `reads_in_visit`.
#[must_use = "Pass the effective NoteRequest into WalkRequest."]
pub(crate) fn effective_notes<P, O, I>(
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

impl<
    Pass,
    Nodes,
    I,
    S,
    L,
    H,
    P,
    O,
    X,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>, Tab: ryo_table::table::interface::TableServicePort, Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> NumberedConsumer for VisitConsumer<'_, '_, Pass, Nodes, I, S, L, H, P, O, X, D, Tab, Lookup>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables<I>,
    O: FileProject,
    Pass: ScreeningPass<S, L, H, P, I>,
    Nodes: NodeFactoryServicePort<S, I>,
    I: Instruments,
    X: CrossFileSink<S, I>,
{
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        self.delivered = Count::from(usize::from(self.delivered).saturating_add(1_usize));
        if usize::from(self.delivered) == 1_usize {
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
            self.result = Some(self.eval.evaluate_file_body(
                self.file,
                self.demand,
                Some(lent),
                self.scratch,
                self.findings,
                self.sink,
            ));
        }
    }
}

/// Constructed sub-service owning per-file reader delivery and evaluation dispatch.
pub(crate) struct FileLendService<Pass, Nodes, Sym, L, I, D, Tab, Lookup> {
    /// Per-file evaluation child service.
    eval: EvaluationService<Pass, Nodes, L, I, D, Tab, Lookup>,
    /// Language symbol table collaborator for clearing per-visit arenas.
    symbols: Sym,
    /// Measuring adapter.
    instruments: I,
}

impl<Pass, Nodes, Sym, L, I, D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>, Tab: ryo_table::table::interface::TableServicePort, Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    core::fmt::Debug for FileLendService<Pass, Nodes, Sym, L, I, D, Tab, Lookup>
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(FileLendService))
            .finish_non_exhaustive()
    }
}

impl<Pass, Nodes, Sym, L, I, D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>, Tab: ryo_table::table::interface::TableServicePort, Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort>
    FileLendService<Pass, Nodes, Sym, L, I, D, Tab, Lookup>
where
    Sym: SymbolTable,
    L: Locate,
    I: Instruments,
{
    /// Constructs a [`FileLendService`] owning `pass`, `nodes`, `symbols`, and `instruments`.
    #[must_use = "Store FileLendService inside ScanService."]
    pub(crate) fn new(
        pass: Pass,
        nodes: Nodes,
        symbols: Sym,
        dictionaries: D,
        table: Tab, lookup: Lookup,
        instruments: I,
    ) -> Self {
        let eval = EvaluationService::new(pass, nodes, dictionaries, table, lookup, instruments.clone());
        Self {
            eval,
            symbols,
            instruments,
        }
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
    pub(crate) fn evaluate_no_lend<S, H, P, O>(
        &self,
        file: &ScanFile<'_, P, O>,
        demand: &FileDemand,
        scratch: &mut ScanScratch<'_, S, L, H, (), I>,
        findings: &mut FileAnswers<S>,
        sink: &mut impl CrossFileSink<S, I>,
    ) -> ScanResult
    where
        S: Tables,
        P: ProjectTables<I>,
        O: FileProject,
        Pass: ScreeningPass<S, L, H, P, I>,
        Nodes: NodeFactoryServicePort<S, I>,
    {
        self.eval.evaluate_file_body::<S, H, P, O, NoFactSource>(
            file, demand, None, scratch, findings, sink,
        )
    }

    /// Drives one claimed [`WorkerFile`] through the worker's retained [`TypedReader`].
    pub(crate) fn visit_with_reader<S, H, P, O, R>(
        &self,
        worker_file: WorkerFile<'_, '_, S, L, H, P, O, I, impl CrossFileSink<S, I>>,
        reader: &mut R,
    ) -> ScanResult
    where
        S: Tables,
        H: HostTables,
        P: ProjectTables<I>,
        O: FileProject,
        Pass: ScreeningPass<S, L, H, P, I>,
        Nodes: NodeFactoryServicePort<S, I>,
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
                status: Ok(()),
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
        let mut loan = VisitBuffers {
            symbols: None,
            table: &self.symbols,
            source_len: Count::from(source_bytes.len()),
            scratch,
        };
        let Some(active) = loan.scratch.core_mut() else {
            self.instruments.leave(read_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Err(ScanError::NotDelivered),
            };
        };

        let symbols = loan
            .symbols
            .insert(std::mem::take(&mut active.visit_symbols));
        let findings_before = findings.rules.len();
        let mut consumer = VisitConsumer {
            instruments: &self.instruments,
            eval: &self.eval,
            file: &file,
            demand,
            scratch: loan.scratch,
            findings,
            sink,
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
    symbols: Option<Symbols>,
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
            if let Some(mut symbols) = self.symbols.take() {
                self.table.clear_symbols(&mut symbols);
                if usize::from(self.source_len)
                    <= crate::scan::constants::LARGE_FILE_SYMBOLS_SHRINK_BYTES
                {
                    core.visit_symbols = symbols;
                }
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
