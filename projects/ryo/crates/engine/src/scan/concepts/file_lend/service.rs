//! Constructed [`FileLendService`] driving `TypedReader::visit` delivery, no-lend host evaluation,
//! and scan measurement window closing.

use super::types::{VisitConsumer, WorkerFile};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{SinkCallback, SinkEvent};
use crate::scan::concepts::evaluation::service::EvaluationService;
use crate::scan::concepts::fact_access::service::BoundFacts;
use crate::scan::concepts::fact_access::types::NoFactSource;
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
    ByteSlice, FactSource, FieldRequest, FileProject, NoteRequest, NumberedConsumer, NumberedFile,
    SymbolTable, Symbols, TypedReader, VisitRequest, WalkRequest, WordRequest,
};
use ryo_operators::{OperatorCatalog, Run};
use ryo_table::{Count, TableError, Tables};
use ryo_tree::{Locate, Presence};

/// Bridges `CrossFileSink` calls into the erased `WorkerFile` callback closure.
///
/// # Errors
///
/// Propagates any [`TableError`] returned by `CrossFileSink::carry`.
pub(crate) fn forward_sink<S, X, I>(
    cross_file: &mut X,
    event: SinkEvent<'_, '_, S, I>,
) -> Result<(), TableError>
where
    I: Instruments,
    S: Tables,
    X: CrossFileSink<S, I>,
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

impl<Pass, Runner, Op, I, S, L, H, P, O> NumberedConsumer
    for VisitConsumer<'_, '_, Pass, Runner, Op, I, S, L, H, P, O>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables<I>,
    O: FileProject,
    Pass: ScreeningPass<S, L, H, P, I>,
    Runner: Run<S>,
    Op: OperatorCatalog,
    I: Instruments,
{
    type Instruments = I;
    fn consume<F>(&mut self, file: NumberedFile<'_, I, F>, symbols: &mut Symbols)
    where
        F: FactSource<Instruments = I>,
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
pub(crate) struct FileLendService<Pass, Runner, Op, Sym, L, I> {
    /// Per-file evaluation child service.
    eval: EvaluationService<Pass, Runner, Op, L, I>,
    /// Language symbol table collaborator for clearing per-visit arenas.
    symbols: Sym,
    /// Measuring adapter.
    instruments: I,
}

impl<Pass, Runner, Op, Sym, L, I> core::fmt::Debug
    for FileLendService<Pass, Runner, Op, Sym, L, I>
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(FileLendService))
            .finish_non_exhaustive()
    }
}

impl<Pass, Runner, Op, Sym, L, I> FileLendService<Pass, Runner, Op, Sym, L, I>
where
    Op: OperatorCatalog,
    Sym: SymbolTable,
    L: Locate,
    I: Instruments,
{
    /// Constructs a [`FileLendService`] owning `pass`, `runner`, `operators`, `symbols`, and `instruments`.
    #[must_use = "Store FileLendService inside ScanService."]
    pub(crate) fn new(
        pass: Pass,
        runner: Runner,
        operators: Op,
        symbols: Sym,
        instruments: I,
    ) -> Self {
        let eval = EvaluationService::new(pass, runner, operators, instruments.clone());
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
        sink: SinkCallback<'_, S, I>,
    ) -> ScanResult
    where
        S: Tables,
        P: ProjectTables<I>,
        O: FileProject,
        Pass: ScreeningPass<S, L, H, P, I>,
        Runner: Run<S>,
    {
        self.eval.evaluate_file_body::<S, H, P, O, NoFactSource>(
            file, demand, None, scratch, findings, sink,
        )
    }

    /// Drives one claimed [`WorkerFile`] through the worker's retained [`TypedReader`].
    pub(crate) fn visit_with_reader<S, H, P, O, R>(
        &self,
        worker_file: WorkerFile<'_, '_, S, L, H, P, O, I>,
        reader: &mut R,
    ) -> ScanResult
    where
        S: Tables,
        H: HostTables,
        P: ProjectTables<I>,
        O: FileProject,
        Pass: ScreeningPass<S, L, H, P, I>,
        Runner: Run<S>,
        R: TypedReader<Instruments = I>,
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
        let words = word_request(demand.needs_words);
        let request = WalkRequest {
            path: file.path,
            file: file.file,
            source: ByteSlice::from(source_bytes),
            fields: field_request(demand.needs_fields),
        };
        let mut loan = VisitTree {
            tree: core.visit_tree.take(),
            scratch,
        };
        let (Some(tree), Some(active)) = (loan.tree.as_mut(), loan.scratch.core_mut()) else {
            self.instruments.leave(read_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Err(ScanError::NotDelivered),
            };
        };

        let mut symbols = std::mem::take(&mut active.visit_symbols);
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
                words,
            },
            tree,
            &mut symbols,
            &mut consumer,
        );
        let delivered = usize::from(consumer.delivered);
        let eval_result = consumer.result;

        let clear_start = self.instruments.enter(ScanPoint::ScanClear.into());
        drop(loan);
        self.return_symbols(scratch, symbols, Count::from(source_bytes.len()));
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
            findings.rules.truncate(findings_before);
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

    /// Clears and returns the symbol buffer to `scratch`, shrinking oversized
    /// allocations immediately after large files.
    fn return_symbols<S, H>(
        &self,
        scratch: &mut ScanScratch<'_, S, L, H, (), I>,
        mut symbols: Symbols,
        source_len: Count,
    ) where
        S: Tables,
    {
        self.symbols.clear_symbols(&mut symbols);
        let retained_symbols =
            if usize::from(source_len) > crate::scan::constants::LARGE_FILE_SYMBOLS_SHRINK_BYTES {
                drop(symbols);
                Symbols::default()
            } else {
                symbols
            };
        if let Some(core_back) = scratch.core_mut() {
            core_back.visit_symbols = retained_symbols;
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

/// Returns the reader's reusable tree on every exit, including unwinding.
struct VisitTree<'a, 's, S: Tables, L, H, I> {
    /// Tree borrowed by the reader until the visit ends.
    tree: Option<ryo_tree::FileTree<I>>,
    /// The scratch state used by the file consumer.
    scratch: &'a mut ScanScratch<'s, S, L, H, (), I>,
}
impl<S: Tables, L, H, I> Drop for VisitTree<'_, '_, S, L, H, I> {
    fn drop(&mut self) {
        if let Some(core) = self.scratch.core_mut() {
            core.visit_tree = self.tree.take();
            if let Some(tree) = &mut core.visit_tree {
                ryo_tree::tree_write::service::clear(tree);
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
