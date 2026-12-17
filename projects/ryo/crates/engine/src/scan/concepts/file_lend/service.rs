//! Constructed [`FileLendService`] driving `TypedReader::visit` delivery, no-lend host evaluation,
//! and scan measurement window closing.
use super::interface::{FileLendServicePort, NoLendServicePort, ReaderLendServicePort};
use super::types::WorkerFile;
use crate::host_tables::interface::HostTablesServicePort;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::evaluation::interface::{
    EvaluationServicePort, EvaluationSessionServicePort,
};
use crate::scan::concepts::fact_access::interface::FactAccessServicePort;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::errors::ScanError;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::FileBytes;
use crate::scan::types::{BindingLayout, EnabledRule, FileRead, ProjectNotes, ScanFile, ScanPoint};
use crate::scan::types::{FileAnswers, ScanCounters, ScanResult};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, VisitServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_operators::run::interface::RunServicePort;

use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::Presence;

/// Track delivery separately from the parser's final success or failure.
struct DeliveryState<'a, V, S: Tables> {
    /// Evaluation session borrowing the worker and output.
    eval: Option<V>,
    /// Runtime inputs and destination for this file.
    input: WorkerFile<'a, S>,
    /// The parser must deliver precisely once.
    delivered: Count,
    /// First answer, accepted only after the visit succeeds.
    result: Option<ScanResult>,
}
/// Borrow the facts belonging to this delivery only.
struct DeliveryReader<'a, C, F>(&'a mut C, &'a mut F);
impl<'a, C, F> DeliveryReader<'a, C, F> {
    /// Bind the model to its receiver before delivery.
    pub(super) fn with(consumer: &'a mut C, facts: &'a mut F) -> Self {
        Self(consumer, facts)
    }
}
impl<'a, C, F> From<(&'a mut C, &'a mut F)> for DeliveryReader<'a, C, F> {
    fn from((consumer, facts): (&'a mut C, &'a mut F)) -> Self {
        Self::with(consumer, facts)
    }
}
impl<A, I, V, S> NumberedConsumer for FileLendService<&A, &I, DeliveryState<'_, V, S>>
where
    A: FactAccessServicePort,
    V: EvaluationSessionServicePort<S, A::Instruments>,
    S: Tables,
{
    type Session<'a, F>
        = DeliveryReader<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<A, I, V, S, F> ConsumeServicePort
    for DeliveryReader<'_, FileLendService<&A, &I, DeliveryState<'_, V, S>>, F>
where
    A: FactAccessServicePort,
    V: EvaluationSessionServicePort<S, A::Instruments>,
    S: Tables,
    F: FactSource,
{
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        let Self(worker, model) = self;
        let consumer = &mut worker.binding;
        consumer.delivered = Count::from(usize::from(consumer.delivered).saturating_add(1_usize));
        if usize::from(consumer.delivered) == 1_usize {
            let Some(eval) = consumer.eval.take() else {
                return;
            };
            let mut facts = A::File::from((worker.policies, model));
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

            consumer.result = Some(eval.evaluate_file_body(
                consumer.input.file,
                consumer.input.demand,
                Some(lent),
                consumer.input.findings,
            ));
        }
    }
}
/// Selected policies retained for all language readers.
pub(super) struct FileLendService<W, I, B = ()> {
    /// Selected policies or a borrow of the active facts policy.
    policies: W,
    /// Measurement adapter shared across all file visits.
    instruments: I,
    /// Active language visit or pending numbered delivery.
    binding: B,
}
/// Typed choices retained for the life of the worker.
pub(super) struct LendPolicies<E, A, Sym> {
    /// Selected evaluation policy.
    eval: E,
    /// Access to the reader's fact model.
    access: A,
    /// Releases temporary spelling storage.
    symbols: Sym,
}
impl<W, I, B> Debug for FileLendService<W, I, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileLendService))
            .finish_non_exhaustive()
    }
}
impl<W, I> AsRef<W> for FileLendService<W, I> {
    fn as_ref(&self) -> &W {
        &self.policies
    }
}
impl<E, A, Sym, I: Instruments> FileLendService<LendPolicies<E, A, Sym>, I> {
    /// Retain the policies selected by the caller.
    pub(super) fn new(eval: E, access: A, symbols: Sym, instruments: I) -> Self {
        Self {
            policies: LendPolicies {
                eval,
                access,
                symbols,
            },
            instruments,
            binding: (),
        }
    }
}

impl<'a, 's, S: Tables, I: Instruments, W, D, L, H, Exec: RunServicePort<S>, X, T, R>
    From<(
        &'a W,
        &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
        X,
        R,
        T,
    )> for FileLendService<&'a D, &'a I, (&'a mut ScanScratch<'s, S, L, H, (), I, Exec>, X, R, T)>
where
    W: FileLendServicePort<S, I> + AsRef<D>,
{
    fn from(
        (worker, buffers, sink, reader, policies): (
            &'a W,
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            X,
            R,
            T,
        ),
    ) -> Self {
        Self {
            policies: worker.as_ref(),
            instruments: worker.instruments(),
            binding: (buffers, sink, reader, policies),
        }
    }
}

impl<'a, 's, S: Tables, I: Instruments, W, D, L, H, Exec: RunServicePort<S>, X, T>
    From<(&'a W, &'a mut ScanScratch<'s, S, L, H, (), I, Exec>, X, T)>
    for FileLendService<&'a D, &'a I, (&'a mut ScanScratch<'s, S, L, H, (), I, Exec>, X, (), T)>
where
    W: FileLendServicePort<S, I> + AsRef<D>,
{
    fn from(
        (worker, buffers, sink, policies): (
            &'a W,
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            X,
            T,
        ),
    ) -> Self {
        Self {
            policies: worker.as_ref(),
            instruments: worker.instruments(),
            binding: (buffers, sink, (), policies),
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
struct VisitBuffers<'a, 's, S: Tables, L, H, I, Sym: SymbolTable, Exec: RunServicePort<S>> {
    /// Per-visit symbol storage lent to the reader.
    symbols: Symbols,
    /// The worker's symbol table operations.
    table: &'a Sym,
    /// Release oversized arenas even if the reader aborts the visit.
    source_len: Count,
    /// The scratch state used by the file consumer.
    scratch: &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
}
impl<'a, 's, S: Tables, L, H, I, Sym: SymbolTable, Exec: RunServicePort<S>>
    VisitBuffers<'a, 's, S, L, H, I, Sym, Exec>
{
    /// Guard the spelling storage while the walk may unwind.
    pub(super) fn with(
        symbols: Symbols,
        table: &'a Sym,
        source_len: Count,
        scratch: &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
    ) -> Self {
        Self {
            symbols,
            table,
            source_len,
            scratch,
        }
    }
}

impl<S: Tables, L, H, I, Sym: SymbolTable, Exec: RunServicePort<S>> Drop
    for VisitBuffers<'_, '_, S, L, H, I, Sym, Exec>
{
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

impl<S: Tables> Debug for WorkerFile<'_, S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(WorkerFile))
            .field(stringify!(file), &self.file)
            .finish_non_exhaustive()
    }
}
impl<S, E, A, Sym, I> FileLendServicePort<S, I> for FileLendService<LendPolicies<E, A, Sym>, I>
where
    S: Tables,
    I: Instruments,
    E: EvaluationServicePort<S, I> + Send + Sync,
    A: FactAccessServicePort<Instruments = I> + Send + Sync,
    Sym: SymbolTable + Send + Sync,
{
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Session<'a, 's, L, H, X, Exec, P, O>
        = FileLendService<
        &'a LendPolicies<E, A, Sym>,
        &'a I,
        (
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            &'a mut X,
            (),
            (&'a [P], &'a O),
        ),
    >
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        H: HostTablesServicePort + 's,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a;
    type Visit<'a, 's, L, H, X, Exec, R, P, O>
        = FileLendService<
        &'a LendPolicies<E, A, Sym>,
        &'a I,
        (
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            &'a mut X,
            &'a mut R,
            (&'a [P], &'a O),
        ),
    >
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        H: HostTablesServicePort + 's,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a,
        R: TypedReader + 'a;
}
impl<S, E, A, Sym, I, L, H, X, Exec, P, O> NoLendServicePort<S, I>
    for FileLendService<
        &LendPolicies<E, A, Sym>,
        &I,
        (
            &mut ScanScratch<'_, S, L, H, (), I, Exec>,
            &mut X,
            (),
            (&[P], &O),
        ),
    >
where
    S: Tables,
    I: Instruments,
    E: EvaluationServicePort<S, I> + Send + Sync,
    A: FactAccessServicePort<Instruments = I> + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    L: Locate,
    H: HostTablesServicePort,
    X: CrossFileSinkServicePort<S, I>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    Exec: RunServicePort<S>,
{
    fn evaluate_no_lend(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<S>,
    ) -> ScanResult {
        E::Session::from((
            &self.policies.eval,
            self.binding.0,
            self.binding.1,
            self.binding.3,
        ))
        .evaluate_file_body(file, demand, None::<LentFile<'_, A::Empty<'_>>>, findings)
    }
}
impl<S, E, A, Sym, I, L, H, X, Exec, R, P, O> ReaderLendServicePort<S, I>
    for FileLendService<
        &LendPolicies<E, A, Sym>,
        &I,
        (
            &mut ScanScratch<'_, S, L, H, (), I, Exec>,
            &mut X,
            &mut R,
            (&[P], &O),
        ),
    >
where
    S: Tables,
    I: Instruments,
    E: EvaluationServicePort<S, I> + Send + Sync,
    A: FactAccessServicePort<Instruments = I> + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    L: Locate,
    H: HostTablesServicePort,
    X: CrossFileSinkServicePort<S, I>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    Exec: RunServicePort<S>,
    R: TypedReader,
{
    fn visit_with_reader(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<S>,
    ) -> ScanResult {
        let (scratch, sink, reader, policies) = self.binding;
        let read_start = self.instruments.enter(ScanPoint::ScanReadParse.into());
        let Some(core) = scratch.core_mut() else {
            self.instruments.leave(read_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Err(ScanError::NotDelivered),
            };
        };
        let source_bytes: &[u8] = source_bytes(file.read).into();
        let bindings = core.shared.state().bindings;
        let layout_reads_notes = |enabled: &EnabledRule| {
            let Some(spec) = bindings.get(usize::from(enabled.binding.0)) else {
                return false;
            };
            let BindingLayout::Selected(idx) = spec.layout else {
                return false;
            };
            policies
                .0
                .get(usize::from(idx))
                .is_some_and(|project| project.reads_in_visit() == NoteRequest::Wanted)
        };
        let notes = if matches!(file.project, ProjectNotes::Wanted { .. })
            || file.rules.rules.iter().any(layout_reads_notes)
        {
            NoteRequest::Wanted
        } else {
            NoteRequest::Unwanted
        };
        let request = WalkRequest {
            path: file.path,
            file: file.file,
            source: ByteSlice::from(source_bytes),
            fields: field_request(demand.needs_fields),
        };
        let worker_symbols = std::mem::take(&mut core.visit_symbols);
        let mut loan = VisitBuffers::with(
            worker_symbols,
            &self.policies.symbols,
            Count::from(source_bytes.len()),
            scratch,
        );
        let symbols = &mut loan.symbols;
        let findings_before = findings.rules.len();

        let (visit_res, delivered, eval_result) = {
            let mut consumer = FileLendService {
                policies: &self.policies.access,
                instruments: self.instruments,
                binding: DeliveryState {
                    eval: Some(E::Session::from((
                        &self.policies.eval,
                        &mut *loan.scratch,
                        sink,
                        policies,
                    ))),
                    input: WorkerFile {
                        file,
                        demand,
                        findings,
                    },
                    delivered: Count::from(0_usize),
                    result: None,
                },
            };
            let visit_res = R::Session::from((reader, &mut consumer)).visit(
                VisitRequest {
                    request,
                    naming: file.naming,
                    notes,
                    words: word_request(demand.needs_words),
                },
                symbols,
            );
            (
                visit_res,
                usize::from(consumer.binding.delivered),
                consumer.binding.result,
            )
        };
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

/// A missing or unreadable input has no source bytes to lend to the language.
fn source_bytes(read: FileRead<'_>) -> FileBytes<'_> {
    match read {
        FileRead::Available { bytes, .. } => bytes,
        FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
    }
}
