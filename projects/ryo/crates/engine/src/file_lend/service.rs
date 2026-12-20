//! Constructed [`FileLendService`] driving `TypedReader::visit` delivery, no-lend host evaluation,
//! and scan measurement window closing.
use super::interface::{FileLendServicePort, NoLendServicePort, ReaderLendServicePort};
use super::types::WorkerFile;
use crate::file_visit::types::{FileDemand, ScanScratch};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::evaluation::interface::{
    EvaluationServicePort, EvaluationSessionServicePort as _,
};
use crate::scan::concepts::fact_access::interface::FactAccessServicePort;
use crate::scan::concepts::rule_eval::types::{LentFile, LentFileLoan};
use crate::scan::constants::LARGE_FILE_SYMBOLS_SHRINK_BYTES;
use crate::scan::errors::ScanError;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::{
    BindingLayout, EnabledRule, FileAnswers, FileBytes, FileRead, ProjectNotes, ScanBinding,
    ScanCounters, ScanFile, ScanPoint, ScanResult,
};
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
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    FieldRequest, NoteRequest, VisitRequest, WalkRequest, WordRequest,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::Presence;
use std::panic::{self, AssertUnwindSafe};

/// Selected policies retained for all language readers or one active session state.
pub(super) struct FileLendService<S> {
    /// Owned policies, active session state, or pending numbered delivery.
    state: S,
}

/// Typed choices retained for the life of the worker.
pub(super) struct LendPolicies<E, A, Sym, I> {
    /// Selected evaluation policy.
    eval: E,
    /// Access to the reader's fact model.
    access: A,
    /// Releases temporary spelling storage.
    symbols: Sym,
    /// Measurement adapter shared across all file visits.
    instruments: I,
}

/// Active state of a no-lend evaluation session.
pub(super) struct NoLendState<'a, P, B, X, Pr, O> {
    /// Retained evaluation and fact policies.
    policies: &'a P,
    /// Worker scratch borrowed for the duration of the session.
    scratch: &'a mut B,
    /// Cross-file crossing sink borrowed for the duration of the session.
    sink: &'a mut X,
    /// Project table providers for this scan.
    projects: &'a [Pr],
    /// File-project policy for this scan.
    file_project: &'a O,
}

/// Active state of a reader-backed file-lend session.
pub(super) struct ReaderLendState<'a, P, I, B, X, R, Pr, O> {
    /// Retained evaluation, fact, and symbol policies.
    policies: &'a P,
    /// Measurement adapter borrowed from the owning service.
    instruments: &'a I,
    /// Worker scratch borrowed for the duration of the visit.
    scratch: &'a mut B,
    /// Cross-file crossing sink borrowed for the duration of the visit.
    sink: &'a mut X,
    /// Language reader driving `TypedReader::visit`.
    reader: &'a mut R,
    /// Project table providers for this scan.
    projects: &'a [Pr],
    /// File-project policy for this scan.
    file_project: &'a O,
}

/// Borrowed evaluation inputs held until `ConsumeServicePort::consume` receives the lent file.
pub(super) struct PendingDelivery<'a, E, B, X, Pr, O> {
    /// Selected evaluation policy.
    eval: &'a E,
    /// Worker scratch borrowed for the visit.
    scratch: &'a mut B,
    /// Cross-file crossing sink borrowed for the visit.
    sink: &'a mut X,
    /// Project table providers for this scan.
    projects: &'a [Pr],
    /// File-project policy for this scan.
    file_project: &'a O,
}

/// Tracks delivery separately from the parser's final success or failure.
pub(super) struct DeliveryState<'a, E, A, B, X, Pr, O, F> {
    /// Active fact-access policy borrowed for numbered delivery.
    access: &'a A,
    /// Evaluation inputs consumed on the first delivery.
    delivery: Option<PendingDelivery<'a, E, B, X, Pr, O>>,
    /// Runtime inputs and destination for this file.
    input: WorkerFile<'a, F>,
    /// The parser must deliver precisely once.
    delivered: Count,
    /// First answer, accepted only after the visit succeeds.
    result: Option<ScanResult>,
}

/// Pairs an active delivery consumer with the deferred per-file facts model.
pub(super) struct DeliverySession<'a, C, F> {
    /// Consumer retaining delivery counters and evaluation state.
    consumer: &'a mut C,
    /// Deferred per-file facts offered during delivery.
    facts: &'a mut F,
}

impl<S> Debug for FileLendService<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileLendService))
            .finish_non_exhaustive()
    }
}

impl<P> AsRef<P> for FileLendService<P> {
    fn as_ref(&self) -> &P {
        &self.state
    }
}

impl<E, A, Sym, I: Instruments> FileLendService<LendPolicies<E, A, Sym, I>> {
    /// Retain the policies selected by the caller.
    pub(super) const fn new(eval: E, access: A, symbols: Sym, instruments: I) -> Self {
        Self {
            state: LendPolicies {
                eval,
                access,
                symbols,
                instruments,
            },
        }
    }
}

impl<'a, 's, S: Tables, I: Instruments, W, D, L, Exec: RunServicePort<S>, X, Pr, O>
    From<(
        &'a W,
        &'a mut ScanScratch<'s, S, L, (), I, Exec>,
        &'a mut X,
        &'a [Pr],
        &'a O,
    )> for FileLendService<NoLendState<'a, D, ScanScratch<'s, S, L, (), I, Exec>, X, Pr, O>>
where
    W: FileLendServicePort<S, I> + AsRef<D>,
{
    fn from(
        (worker, scratch, sink, projects, file_project): (
            &'a W,
            &'a mut ScanScratch<'s, S, L, (), I, Exec>,
            &'a mut X,
            &'a [Pr],
            &'a O,
        ),
    ) -> Self {
        Self {
            state: NoLendState {
                policies: worker.as_ref(),
                scratch,
                sink,
                projects,
                file_project,
            },
        }
    }
}

impl<'a, 's, S: Tables, I: Instruments, W, D, L, Exec: RunServicePort<S>, X, R, Pr, O>
    From<(
        &'a W,
        &'a mut ScanScratch<'s, S, L, (), I, Exec>,
        &'a mut X,
        &'a mut R,
        &'a [Pr],
        &'a O,
    )>
    for FileLendService<ReaderLendState<'a, D, I, ScanScratch<'s, S, L, (), I, Exec>, X, R, Pr, O>>
where
    W: FileLendServicePort<S, I> + AsRef<D>,
{
    fn from(
        (worker, scratch, sink, reader, projects, file_project): (
            &'a W,
            &'a mut ScanScratch<'s, S, L, (), I, Exec>,
            &'a mut X,
            &'a mut R,
            &'a [Pr],
            &'a O,
        ),
    ) -> Self {
        Self {
            state: ReaderLendState {
                policies: worker.as_ref(),
                instruments: worker.instruments(),
                scratch,
                sink,
                reader,
                projects,
                file_project,
            },
        }
    }
}

impl<'a, C, F> From<(&'a mut C, &'a mut F)> for FileLendService<DeliverySession<'a, C, F>> {
    fn from((consumer, facts): (&'a mut C, &'a mut F)) -> Self {
        Self {
            state: DeliverySession { consumer, facts },
        }
    }
}

impl<S, I, L, Exec, E, A, X, P, O, Ans> NumberedConsumer
    for FileLendService<
        DeliveryState<'_, E, A, ScanScratch<'_, S, L, (), I, Exec>, X, P, O, FileAnswers<Ans>>,
    >
where
    S: Tables<Answers = Ans>,
    I: Instruments,
    L: Locate,
    Exec: RunServicePort<S>,
    E: EvaluationServicePort<S, I>,
    A: FactAccessServicePort,
    X: CrossFileSinkServicePort<S, I>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
{
    type Session<'a, F>
        = FileLendService<DeliverySession<'a, Self, F>>
    where
        Self: 'a,
        F: FactSource + 'a;
}

impl<S, I, L, Exec, E, A, X, P, O, F, Ans> ConsumeServicePort
    for FileLendService<
        DeliverySession<
            '_,
            FileLendService<
                DeliveryState<
                    '_,
                    E,
                    A,
                    ScanScratch<'_, S, L, (), I, Exec>,
                    X,
                    P,
                    O,
                    FileAnswers<Ans>,
                >,
            >,
            F,
        >,
    >
where
    S: Tables<Answers = Ans>,
    I: Instruments,
    L: Locate,
    Exec: RunServicePort<S>,
    E: EvaluationServicePort<S, I>,
    A: FactAccessServicePort,
    X: CrossFileSinkServicePort<S, I>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    F: FactSource,
{
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        let DeliverySession { consumer, facts } = self.state;
        let state = &mut consumer.state;
        state.delivered = Count::from(usize::from(state.delivered).saturating_add(1_usize));
        if usize::from(state.delivered) == 1_usize {
            let Some(pending) = state.delivery.take() else {
                return;
            };
            let mut access = A::File::from((state.access, facts));
            let lent = LentFile {
                source: file.source,
                tree: file.tree,
                words: file.words,
                fact_words: file.fact_words,
                named_words: file.named_words,
                fields: file.fields,
                completeness: file.completeness,
                notes: file.notes,
                facts: &mut access,
                symbols,
            };
            state.result = Some(
                E::Session::from((
                    pending.eval,
                    pending.scratch,
                    pending.sink,
                    pending.projects,
                    pending.file_project,
                    LentFileLoan::Lent(lent),
                ))
                .evaluate_file_body(
                    state.input.file,
                    state.input.demand,
                    state.input.findings,
                ),
            );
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

/// Request projected token words only when a selected binding needs them.
fn word_request(needs_words: Presence) -> WordRequest {
    match needs_words {
        Presence::Present => WordRequest::Wanted,
        Presence::Absent => WordRequest::Unwanted,
    }
}

/// Expected number of file deliveries for one `TypedReader::visit` call.
const EXPECTED_DELIVERY_COUNT: usize = 1_usize;

/// Rolls back partial rule outcomes when delivery failed or was duplicated, returning the final result.
fn finish_visit<A>(
    visit_res: Result<(), WalkError>,
    delivered: Count,
    eval_result: Option<ScanResult>,
    findings: &mut FileAnswers<A>,
    findings_before: Count,
) -> ScanResult {
    let error = match (visit_res, usize::from(delivered)) {
        (Err(error), _) => ScanError::Walk(error),
        (Ok(()), EXPECTED_DELIVERY_COUNT) => {
            if let Some(result) = eval_result {
                return result;
            }
            ScanError::NotDelivered
        }
        (Ok(()), _) => ScanError::NotDelivered,
    };
    findings.rules.truncate(usize::from(findings_before));
    ScanResult {
        counters: eval_result.map_or_else(ScanCounters::default, |result| result.counters),
        status: Err(error),
    }
}

impl<F> Debug for WorkerFile<'_, F> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(WorkerFile))
            .field(stringify!(file), &self.file)
            .finish_non_exhaustive()
    }
}

impl<S, E, A, Sym, I> FileLendServicePort<S, I> for FileLendService<LendPolicies<E, A, Sym, I>>
where
    S: Tables,
    I: Instruments,
    E: EvaluationServicePort<S, I> + Send + Sync,
    A: FactAccessServicePort<Instruments = I> + Send + Sync,
    Sym: SymbolTable + Send + Sync,
{
    fn instruments(&self) -> &I {
        &self.state.instruments
    }
    type Session<'a, 's, L, X, Exec, P, O>
        = FileLendService<
        NoLendState<'a, LendPolicies<E, A, Sym, I>, ScanScratch<'s, S, L, (), I, Exec>, X, P, O>,
    >
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a;
    type Visit<'a, 's, L, X, Exec, R, P, O>
        = FileLendService<
        ReaderLendState<
            'a,
            LendPolicies<E, A, Sym, I>,
            I,
            ScanScratch<'s, S, L, (), I, Exec>,
            X,
            R,
            P,
            O,
        >,
    >
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a,
        R: TypedReader + 'a;
}

impl<S, E, A, Sym, I, L, X, Exec, P, O, Ans> NoLendServicePort<Ans>
    for FileLendService<
        NoLendState<'_, LendPolicies<E, A, Sym, I>, ScanScratch<'_, S, L, (), I, Exec>, X, P, O>,
    >
where
    S: Tables<Answers = Ans>,
    I: Instruments,
    E: EvaluationServicePort<S, I> + Send + Sync,
    A: FactAccessServicePort<Instruments = I> + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    L: Locate,
    X: CrossFileSinkServicePort<S, I>,
    P: ProjectTablesServicePort<I>,
    O: FileProject,
    Exec: RunServicePort<S>,
{
    fn evaluate_no_lend(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<Ans>,
    ) -> ScanResult {
        let NoLendState {
            policies,
            scratch,
            sink,
            projects,
            file_project,
        } = self.state;
        E::Session::from((
            &policies.eval,
            scratch,
            sink,
            projects,
            file_project,
            LentFileLoan::<'_, A::Empty<'_>>::Absent,
        ))
        .evaluate_file_body(file, demand, findings)
    }
}

impl<S, E, A, Sym, I, L, X, Exec, R, P, O, Ans>
    FileLendService<
        ReaderLendState<
            '_,
            LendPolicies<E, A, Sym, I>,
            I,
            ScanScratch<'_, S, L, (), I, Exec>,
            X,
            R,
            P,
            O,
        >,
    >
where
    S: Tables<Answers = Ans>,
    I: Instruments,
    P: ProjectTablesServicePort<I>,
    Exec: RunServicePort<S>,
{
    /// Resolve whether `file` or any selected layout requires parser notes during `TypedReader::visit`.
    fn note_request(&self, file: &ScanFile<'_>, bindings: &[ScanBinding]) -> NoteRequest {
        let layout_reads_notes = |enabled: &EnabledRule| {
            let Some(spec) = bindings.get(usize::from(enabled.binding.0)) else {
                return false;
            };
            let BindingLayout::Selected(idx) = spec.layout else {
                return false;
            };
            self.state
                .projects
                .get(usize::from(idx))
                .is_some_and(|table| table.reads_in_visit() == NoteRequest::Wanted)
        };
        if matches!(file.project, ProjectNotes::Wanted { .. })
            || file.rules.rules.iter().any(layout_reads_notes)
        {
            NoteRequest::Wanted
        } else {
            NoteRequest::Unwanted
        }
    }
}

impl<S, E, A, Sym, I, L, X, Exec, R, P, O, Ans> ReaderLendServicePort<Ans>
    for FileLendService<
        ReaderLendState<
            '_,
            LendPolicies<E, A, Sym, I>,
            I,
            ScanScratch<'_, S, L, (), I, Exec>,
            X,
            R,
            P,
            O,
        >,
    >
where
    S: Tables<Answers = Ans>,
    I: Instruments,
    E: EvaluationServicePort<S, I> + Send + Sync,
    A: FactAccessServicePort<Instruments = I> + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    L: Locate,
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
        findings: &mut FileAnswers<Ans>,
    ) -> ScanResult {
        let notes = {
            let Some(core) = self.state.scratch.core.as_ref() else {
                let read_start = self
                    .state
                    .instruments
                    .enter(ScanPoint::ScanReadParse.into());
                self.state.instruments.leave(read_start, &[]);
                return ScanResult {
                    counters: ScanCounters::default(),
                    status: Err(ScanError::NotDelivered),
                };
            };
            self.note_request(file, core.shared.bindings)
        };
        let ReaderLendState {
            policies,
            instruments,
            scratch,
            sink,
            reader,
            projects,
            file_project,
        } = self.state;
        let read_start = instruments.enter(ScanPoint::ScanReadParse.into());
        let Some(core) = scratch.core.as_mut() else {
            instruments.leave(read_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Err(ScanError::NotDelivered),
            };
        };
        let source_bytes: &[u8] = source_bytes(file.read).into();
        let source_len = source_bytes.len();
        let request = WalkRequest {
            path: file.path,
            file: file.file,
            source: ByteSlice::from(source_bytes),
            fields: field_request(demand.needs_fields),
        };
        let mut worker_symbols = core::mem::take(&mut core.visit_symbols);
        let findings_before = Count::from(findings.rules.len());

        let visit_outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut consumer = FileLendService {
                state: DeliveryState {
                    access: &policies.access,
                    delivery: Some(PendingDelivery {
                        eval: &policies.eval,
                        scratch: &mut *scratch,
                        sink,
                        projects,
                        file_project,
                    }),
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
                    words: if demand.needs_tokens == Presence::Absent
                        && notes == NoteRequest::Unwanted
                    {
                        WordRequest::NodesOnly
                    } else {
                        word_request(demand.needs_words)
                    },
                },
                &mut worker_symbols,
            );
            (visit_res, consumer.state.delivered, consumer.state.result)
        }));

        let clear_start = instruments.enter(ScanPoint::ScanClear.into());
        if let Some(returned_core) = scratch.core.as_mut() {
            policies.symbols.clear_symbols(&mut worker_symbols);
            if source_len <= LARGE_FILE_SYMBOLS_SHRINK_BYTES {
                returned_core.visit_symbols = worker_symbols;
            }
        }
        instruments.leave(clear_start, &[]);
        instruments.leave(read_start, &[]);

        let (visit_res, delivered, eval_result) = match visit_outcome {
            Ok(done) => done,
            Err(payload) => panic::resume_unwind(payload),
        };
        finish_visit(visit_res, delivered, eval_result, findings, findings_before)
    }
}

/// A missing or unreadable input has no source bytes to lend to the language.
fn source_bytes(read: FileRead<'_>) -> FileBytes<'_> {
    match read {
        FileRead::Available { bytes, .. } => bytes,
        FileRead::Missing(_) | FileRead::Unreadable(_) => FileBytes::from(&[][..]),
    }
}
