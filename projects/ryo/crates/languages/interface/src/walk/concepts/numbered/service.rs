//! `NumberedService` constructor, `WalkEngine`, `TypedReader`, and `NumberedReader`.
use super::constants::{
    PROJECTIONS, RETAIN_NOTES_BYTES, RETAIN_WORDS, TRIGGER_NOTES_BYTES, TRIGGER_WORDS,
};
use super::interface::NumberedServicePort;
use super::schema::{CheckedVocabulary, ReaderParts};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::concepts::token_words::types::TokenWordBuffer;
use crate::author::types::{ByteSlice, Bytes, SourcePath, ValidatedSource};
use crate::connection::concepts::facts::interface::FileFactsServicePort;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::interface::SyntaxRenderer as _;
use crate::connection::concepts::fillers::types::SyntaxRendering;
use crate::connection::concepts::parsed_file_visit::interface::{
    ParsedFileVisitServicePort, ParsedVisitServicePort,
};
use crate::connection::concepts::parsed_file_visit::types::NumberedVisitState;
use crate::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::ConsumeServicePort;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as TypedReader,
    VisitServicePort,
};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use crate::connection::concepts::walk_engine::types::OptionalCapabilities;
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FileRelation, FillDemand, LanguageNaming, ProjectUse, Recognition, RenderSupport,
    VisitRequest, WordRequest,
};
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;
use crate::walk::concepts::walk_provider::interface::WalkServicePort as _;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{
    Expansions, OptionalCapability, Provenance, Relation, RelationPromise,
};
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use std::panic::AssertUnwindSafe;

use ryo_table::table::types::{Count, NameText, Position};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{ElementForm, KindBits, TokenDemand};
use ryo_tree::trees::interface::TreesServicePort;

/// Count every callback and lend only the first model while its borrow is valid.
impl<W: Fillers, T> ParsedVisitServicePort<W> for T
where
    T: for<'f, 'a> FnMut(ParsedFile<'f, &'a mut W::File<'f>>),
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        self(file);
    }
}

/// A parser can report several models. Only its first one reaches the adapter.
struct FirstModel<'a, T> {
    /// Adapter selected by the registration.
    receiver: T,
    /// Parser callback count kept outside the adapter.
    calls: &'a mut Count,
}

impl<'a, T> FirstModel<'a, T> {
    /// Bind the parser's counter independently of the selected adapter.
    pub(super) fn with(receiver: T, calls: &'a mut Count) -> Self {
        Self { receiver, calls }
    }
    /// Keep the model lifetime tied to the borrowed syntax tree on every call.
    fn into_visitor<W>(self) -> impl for<'f, 'b> FnMut(ParsedFile<'f, &'b mut W::File<'f>>)
    where
        W: Fillers,
        T: ParsedVisitServicePort<W>,
    {
        let mut receiver = self.receiver;
        move |file| {
            *self.calls = Count::from(usize::from(*self.calls).saturating_add(1_usize));
            if usize::from(*self.calls) == 1 {
                receiver.visit(file);
            }
        }
    }
}

/// Single-delivery gate counting file publications and recording delivery under worker instruments.
struct PublicationGate<'a, I, C> {
    /// Publication count incremented on each parser callback.
    publications: &'a mut Count,
    /// Downstream numbered consumer receiving the first publication.
    consumer: &'a mut C,
    /// Worker instrumentation kit recording delivery.
    instruments: &'a I,
}

impl<I: Instruments, C: NumberedConsumer> NumberedConsumer for PublicationGate<'_, I, C> {
    type Session<'a, F>
        = VisitReader<'a, Self, F>
    where
        Self: 'a,
        F: FileFactsServicePort + 'a;
}

impl<I: Instruments, C: NumberedConsumer, F: FileFactsServicePort> ConsumeServicePort
    for VisitReader<'_, PublicationGate<'_, I, C>, F>
{
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        let calls = &mut *self.primary.publications;
        *calls = Count::from(usize::from(*calls).saturating_add(1_usize));
        if usize::from(*calls) == 1 {
            self.primary.instruments.measure(
                PointName::from(concat!(
                    module_path!(),
                    stringify!(::),
                    stringify!(PublicationGate.consume)
                )),
                || {
                    C::Session::from((&mut *self.primary.consumer, self.secondary))
                        .consume(file, symbols);
                },
            );
        }
    }
}

/// Classify refusal outcomes independently of the reader lifetime.
impl From<WalkError> for LanguageOutcome {
    fn from(error: WalkError) -> Self {
        match error {
            WalkError::WorkerMismatch => LanguageOutcome::WorkerMismatch,
            WalkError::Rejected => LanguageOutcome::Rejected,
            WalkError::Library => LanguageOutcome::Library,
            WalkError::Unsupported => LanguageOutcome::Unsupported,
        }
    }
}
/// Builds a single measurement count entry for `Instruments::leave`.
const fn count_metric(name: CountName, value: CountAmount) -> [MeasurementCount; 1] {
    [MeasurementCount { name, value }]
}

impl<F, T> WalkFactoryServicePort for F
where
    F: Fn() -> T + Send + Sync + 'static,
    T: WalkProviderServicePort,
{
    type Worker = T;

    fn worker(&self) -> Self::Worker {
        self()
    }
}

/// Workers sharing one frozen grammar and symbol vocabulary.
pub(super) struct NumberedService<W, I, D, S, Trees, E, A, B>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    A: CatalogServicePort + Send + Sync + 'static,
    B: DescriptionServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Tree factory selected at registration.
    trees: Trees,
    /// Per-file visitor and fact policies.
    visits: E,
    /// Available relations.
    catalog: A,
    /// Metadata about each declared relation.
    description: B,
    /// Grammar, checked worker and dictionary retained as a single registration.
    registration: CheckedVocabulary<W, W::Worker, D>,
    /// Shared spelling policy supplied at registration.
    table: S,
    /// Measuring adapter injected at link time.
    instruments: I,
}

impl<W, I, D, S, Trees, E, A, B> Debug for NumberedService<W, I, D, S, Trees, E, A, B>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    A: CatalogServicePort + Send + Sync + 'static,
    B: DescriptionServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Validated worker and its provider-selected scratch, or a factory refusal.
enum WorkerState<W: WalkProviderServicePort> {
    /// Validated parser worker paired with its reusable scratch storage.
    Ready {
        /// Parser for this reader.
        walk: W,
        /// Storage reused across calls to the parser.
        scratch: W::Scratch,
    },
    /// Factory produced a worker incompatible with the registered vocabulary.
    Refused(WalkError),
}

/// Per-worker reader opened from `NumberedService`, reusing scratch and per-file dictionaries.
pub(super) struct TypedWalkReader<'a, W, I, D, S: TokenWordsServicePort, Trees, E>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    /// Owning numbered walk sharing vocabulary, frozen base, and instruments.
    walk: &'a W::Worker,
    /// Recorder shared with the language registration.
    instruments: &'a I,
    /// Validated grammar and fixed spellings.
    vocabulary: &'a WalkVocabulary,
    /// Worker tree storage and lookup operations.
    trees: &'a Trees,
    /// Dictionary layers retained across files.
    dictionaries: &'a D,
    /// Model delivery and fact preparation.
    visits: &'a E,
    /// Boundary at which syntax storage is released.
    release: TreeLifetime,
    /// Reusable syntax columns, staging buffers and posting indexes.
    tree: Trees::File,
    /// Per-reader parser and its reusable scratch, or the reason this factory produced an incompatible worker.
    worker: WorkerState<W::Worker>,
    /// Spelling policy and recorder retained across all files on this worker.
    tokens: &'a S,
    /// Reusable token-word buffer populated when `WordRequest::Wanted` is requested.
    words: TokenWordBuffer,
    /// Per-file dictionary layer for catalog fills and concrete renders.
    fact_words: Dictionary,
    /// Independent per-file dictionary layer for named relations.
    named_words: Dictionary,
    /// Reusable per-file notes buffer cleared before each visit.
    notes: Bytes,
}

impl<W, I, D, S: TokenWordsServicePort, Trees, E> Debug
    for TypedWalkReader<'_, W, I, D, S, Trees, E>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Pairs two mutable references for one batch visit, publication gate, or file delivery.
pub(super) struct VisitReader<'a, A, B> {
    /// Primary borrowed participant (`TypedWalkReader`, publication `Count`, or active gate).
    primary: &'a mut A,
    /// Secondary borrowed participant (batch consumer `C` or deferred file facts `F`).
    secondary: &'a mut B,
}

impl<'a, A, B> From<(&'a mut A, &'a mut B)> for VisitReader<'a, A, B> {
    fn from((primary, secondary): (&'a mut A, &'a mut B)) -> Self {
        Self { primary, secondary }
    }
}
impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E, A, B>
    NumberedService<W, I, D, S, Trees, E, A, B>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    A: CatalogServicePort + Send + Sync + 'static,
    B: DescriptionServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    /// Bind the validated language to its selected reader policies.
    pub(super) fn new(
        checked: CheckedVocabulary<W, W::Worker, D>,
        readers: ReaderParts<S, Trees, E>,
        instruments: I,
        catalog: A,
        description: B,
    ) -> Self {
        Self {
            trees: readers.trees,
            visits: readers.visits,
            catalog,
            description,
            registration: checked,
            table: readers.tokens,
            instruments,
        }
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E, A, B> NumberedServicePort
    for NumberedService<W, I, D, S, Trees, E, A, B>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    A: CatalogServicePort + Send + Sync + 'static,
    B: DescriptionServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    type Worker = W::Worker;
    type Typed<'a>
        = TypedWalkReader<'a, W, I, D, S, Trees, E>
    where
        Self: 'a;
    /// Construct a reader's language worker against the registered grammar.
    ///
    /// # Errors
    ///
    /// A factory that changes the grammar or parser configuration after
    /// registration cannot safely reuse the frozen dictionary or cached facts.
    fn try_worker(&self) -> Result<W::Worker, WalkError> {
        let worker = self.registration.workers.worker();
        if worker.configuration_identity() != self.registration.walk.configuration_identity()
            || worker.vocabulary() != self.registration.vocabulary
        {
            return Err(WalkError::WorkerMismatch);
        }
        Ok(worker)
    }

    /// Opens one per-worker typed reader retaining the concrete `Fillers::File` consumer path.
    fn open_typed(&self) -> Self::Typed<'_> {
        let instruments = &self.instruments;
        let open_start = instruments.enter(PointName::from(LanguagePoint::Open));
        let layer_start = instruments.enter(PointName::from(LanguagePoint::OpenLayer));
        let fact_words = self
            .registration
            .dictionaries
            .layer(&self.registration.base);
        let named_words = self
            .registration
            .dictionaries
            .layer(&self.registration.base);
        instruments.leave(layer_start, &[]);
        let reader = Self::Typed::new(
            &self.registration,
            &self.instruments,
            ReaderParts {
                trees: &self.trees,
                visits: &self.visits,
                tokens: &self.table,
            },
            self.try_worker(),
            fact_words,
            named_words,
        );
        instruments.leave(open_start, &[]);
        reader
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E, A, B> WalkEngine
    for NumberedService<W, I, D, S, Trees, E, A, B>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    A: CatalogServicePort + Send + Sync + 'static,
    B: DescriptionServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    fn capabilities(&self) -> OptionalCapabilities {
        let mut promised: Vec<OptionalCapability> = self
            .catalog
            .all()
            .iter()
            .copied()
            .filter(|&relation| self.description.provenance_of(relation) == Provenance::Trees)
            .filter(|&relation| {
                self.registration.walk.coverage(relation)
                    != Coverage::Absent(AbsenceCause::NotYetRead)
            })
            .filter_map(|relation| match self.description.promise_of(relation) {
                RelationPromise::Baseline => None,
                RelationPromise::Optional(capability) => Some(capability),
            })
            .collect();
        promised.extend_from_slice(self.registration.walk.capabilities());
        OptionalCapabilities(promised)
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.registration.walk.configuration_identity()
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        self.registration.walk.coverage(relation)
    }
    fn includes_expansions(&self, relation: Relation) -> Expansions {
        self.registration.walk.includes_expansions(relation)
    }
    fn fill_demand(&self, relation: Relation) -> FillDemand {
        (W::Worker::FILL_DEMAND)(relation)
    }
    fn node_id_demand(&self) -> TokenDemand {
        W::Worker::NODE_ID_DEMAND
    }
    fn kind_count(&self) -> Count {
        W::Worker::KIND_COUNT
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        self.registration.walk.named_declarations()
    }
    type Reader<'a>
        = TypedWalkReader<'a, W, I, D, S, Trees, E>
    where
        Self: 'a;
    fn open(&self) -> Self::Reader<'_> {
        let mut reader = self.open_typed();
        reader.release = TreeLifetime::Batch;
        reader
    }
    fn projections(&self) -> &'static [Relation] {
        PROJECTIONS
    }
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.registration.walk.recognizes(path)
    }
    fn render_support(&self) -> RenderSupport {
        match <W::Worker as Fillers>::Renderer::RENDER {
            SyntaxRendering::Supported(_) => RenderSupport::Supported,
            SyntaxRendering::Unsupported => RenderSupport::Unsupported,
        }
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        self.registration.walk.skips()
    }
    fn source_words(&self) -> SourceWords {
        self.registration.walk.source_words()
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        self.registration.walk.classify_source_words(texts, out);
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.registration.walk.spells(kind)
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        self.registration.walk.unknown_reasons()
    }
    fn uses_project(&self) -> ProjectUse {
        self.registration.walk.uses_project()
    }
    fn vocabulary(&self) -> WalkVocabulary {
        self.registration.walk.vocabulary()
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E> TypedReader
    for TypedWalkReader<'_, W, I, D, S, Trees, E>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    #[cfg(test)]
    fn retained_kinds(&self) -> &[KindBits] {
        self.tree.kind_codes()
    }
    fn release_tree(&mut self) {
        ryo_tree::tree_read::interface::TreeReadServicePort::clear(&mut self.tree);
    }
    type Session<'a, C>
        = VisitReader<'a, Self, C>
    where
        Self: 'a,
        C: NumberedConsumer + 'a;
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E, C> VisitServicePort
    for VisitReader<'_, TypedWalkReader<'_, W, I, D, S, Trees, E>, C>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
    C: NumberedConsumer,
{
    fn visit(
        &mut self,
        VisitRequest {
            request,
            naming,
            notes,
            words,
        }: VisitRequest<'_>,
        symbols: &mut Symbols,
    ) -> Result<(), WalkError> {
        let reader = &mut *self.primary;
        let consumer = &mut *self.secondary;
        let instruments = reader.instruments;
        let walk_point = PointName::from(LanguagePoint::Walk);
        let walk_start = instruments.enter(walk_point);
        let checked = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let (walk, scratch) = match &mut reader.worker {
                WorkerState::Ready { walk, scratch } => (walk, scratch),
                WorkerState::Refused(error) => return Err(*error),
            };
            // Registration owns routing. Use the same classifier that selected this language.
            if naming == LanguageNaming::Detected
                && reader.walk.recognizes(request.path) != Recognition::Reads
            {
                return Err(WalkError::Unsupported);
            }

            let clear_start = instruments.enter(PointName::from(LanguagePoint::WalkClear));
            reader.dictionaries.clear(&mut reader.fact_words);
            reader.dictionaries.clear(&mut reader.named_words);
            instruments.leave(clear_start, &[]);

            let validated = ValidatedSource::from(request.source);
            let mut request = request;
            request.source = ByteSlice::from(&validated);
            let writer_start = instruments.enter(PointName::from(LanguagePoint::WalkWriter));
            let source_len = Count::from(<&[u8]>::from(request.source).len());
            let writer = match words {
                WordRequest::NodesOnly => reader
                    .tree
                    .nodes_only_writer(W::Worker::KIND_COUNT, source_len),
                WordRequest::Wanted | WordRequest::Unwanted => {
                    reader.tree.tokens_writer(W::Worker::KIND_COUNT, source_len)
                }
            };
            instruments.leave(writer_start, &[]);

            let mut publications = Count::from(0_usize);
            let (outcome, elements, visits) = {
                let mut state = NumberedVisitState {
                    notes_request: notes,
                    words_request: words,
                    words: &mut reader.words,
                    fact_words: &mut reader.fact_words,
                    named_words: &mut reader.named_words,
                    notes: &mut reader.notes,
                    symbols,
                    elements: CountAmount::from(0_u64),
                };
                let mut calls = Count::from(0_usize);
                let mut gate = PublicationGate {
                    publications: &mut publications,
                    consumer: &mut *consumer,
                    instruments,
                };
                let outcome = {
                    let receiver = FirstModel::with(
                        E::Session::from((
                            reader.visits,
                            reader.walk,
                            &reader.vocabulary.fields,
                            &mut state,
                            &mut gate,
                            reader.trees.lookup(),
                            reader.tokens,
                        )),
                        &mut calls,
                    );
                    <W::Worker as WalkProviderServicePort>::UseCase::from((
                        &*walk,
                        writer,
                        &mut *scratch,
                        &mut receiver.into_visitor::<W::Worker>(),
                    ))
                    .walk(request)
                };
                (outcome, state.elements, calls)
            };

            scratch.reset_after_file();
            reader.shrink_buffers();
            reader.dictionaries.clear(&mut reader.fact_words);
            reader.dictionaries.clear(&mut reader.named_words);

            outcome?;
            reader.visits.validate(visits)?;
            reader.check_token_kinds();
            if usize::from(visits) != 1 || usize::from(publications) != 1 {
                return Err(WalkError::Unsupported);
            }
            Ok(elements)
        }));
        if checked.is_err() || matches!(reader.release, TreeLifetime::File) {
            reader.tree.clear();
        }
        match checked {
            Err(payload) => {
                if let WorkerState::Ready { scratch, .. } = &mut reader.worker {
                    scratch.reset_after_file();
                }
                reader.shrink_buffers();
                instruments.leave(walk_start, &[]);
                std::panic::resume_unwind(payload)
            }
            Ok(outcome) => reader.report_visit(walk_start, outcome),
        }
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E> NumberedReader
    for TypedWalkReader<'_, W, I, D, S, Trees, E>
where
    E: ParsedFileVisitServicePort<I> + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    #[cfg(test)]
    fn retained_kinds(&self) -> &[KindBits] {
        self.tree.kind_codes()
    }
    fn release_tree(&mut self) {
        self.tree = self.trees.empty();
    }

    type Session<'a, C>
        = VisitReader<'a, Self, C>
    where
        Self: 'a,
        C: NumberedConsumer + 'a;
}

/// Retention policy for syntax storage between files.
enum TreeLifetime {
    /// Clear syntax after every file.
    File,
    /// Retain the last model until the caller releases the batch.
    Batch,
}
impl<'a, W, I, D, S: TokenWordsServicePort, Trees, E> TypedWalkReader<'a, W, I, D, S, Trees, E>
where
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    Trees: TreesServicePort,
    E: ParsedFileVisitServicePort<I> + 'static,
{
    /// Clears per-visit reader buffers and shrinks oversized allocations back to soft caps.
    fn shrink_buffers(&mut self) {
        self.words.0.clear();
        if self.words.0.capacity() > TRIGGER_WORDS {
            self.words.0.shrink_to(RETAIN_WORDS);
        }
        let notes_vec = self.notes.as_mut();
        notes_vec.clear();
        if notes_vec.capacity() > TRIGGER_NOTES_BYTES {
            notes_vec.shrink_to(RETAIN_NOTES_BYTES);
        }
    }
    /// The engine can omit tokens only if no token uses an unspelled node code.
    fn check_token_kinds(&self) {
        debug_assert!(
            (0_u32..).zip(self.tree.kind_codes()).all(|(index, &kind)| {
                usize::from(u16::from(kind)) >= usize::from(self.vocabulary.node_kinds)
                    || self.tree.form_of(Position::from(index)) != ElementForm::Token
                    || self.walk.spells(kind) == TextCarriage::Carries
            }),
            "token in the node vocabulary must carry text"
        );
    }

    /// Close the worker walk point with the actual publication count or rejection.
    fn report_visit(
        &self,
        start: I::Start,
        outcome: Result<CountAmount, WalkError>,
    ) -> Result<(), WalkError> {
        let point = PointName::from(LanguagePoint::Walk);
        match outcome {
            Ok(elements) => {
                self.instruments
                    .outcome(point, OutcomeName::from(LanguageOutcome::Walked));
                self.instruments.leave(
                    start,
                    &count_metric(CountName::from(LanguageCount::Elements), elements),
                );
                Ok(())
            }
            Err(error) => {
                self.instruments
                    .outcome(point, OutcomeName::from(LanguageOutcome::from(error)));
                self.instruments.leave(start, &[]);
                Err(error)
            }
        }
    }

    /// Bind the checked worker and its two spelling layers to the reader.
    pub(super) fn new(
        registration: &'a CheckedVocabulary<W, W::Worker, D>,
        instruments: &'a I,
        readers: ReaderParts<&'a S, &'a Trees, &'a E>,
        worker: Result<W::Worker, WalkError>,
        fact_words: Dictionary,
        named_words: Dictionary,
    ) -> Self {
        Self {
            walk: &registration.walk,
            instruments,
            vocabulary: &registration.vocabulary,
            trees: readers.trees,
            dictionaries: &registration.dictionaries,
            visits: readers.visits,
            release: TreeLifetime::File,
            tree: readers.trees.empty(),
            worker: match worker {
                Ok(walk) => {
                    let scratch = walk.parser_scratch();
                    WorkerState::Ready { walk, scratch }
                }
                Err(error) => WorkerState::Refused(error),
            },
            tokens: readers.tokens,
            fact_words,
            named_words,
            words: TokenWordBuffer::empty(),
            notes: Bytes::empty(),
        }
    }
}

impl From<WordRequest> for TokenDemand {
    fn from(words: WordRequest) -> Self {
        match words {
            WordRequest::NodesOnly => Self::NodesOnly,
            WordRequest::Wanted | WordRequest::Unwanted => Self::WithTokens,
        }
    }
}
