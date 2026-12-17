//! `NumberedWalk` constructor, `WalkEngine`, `TypedReader`, and `NumberedReader`.
use super::constants::{
    PROJECTIONS, RETAIN_NOTES_BYTES, RETAIN_WORDS, TRIGGER_NOTES_BYTES, TRIGGER_WORDS,
};
use super::interface::{LanguageRegistration, RegistrationServicePort};
use super::schema::{CheckedVocabulary, NumberedWalk};
use super::types::{OrdinaryRegistration, TypedWalkReader, VisitSession};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::types::{Bytes, SourcePath};
use crate::connection::concepts::file_visit::types::NumberedVisitState;
use crate::connection::concepts::fillers::interface::{
    FillersServicePort as Fillers, SyntaxRenderer as _,
};
use crate::connection::concepts::language_connection::interface::LanguageConnectionServicePort as _;
use crate::connection::concepts::language_connection::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as TypedReader,
    VisitServicePort,
};
use crate::connection::concepts::vocabulary::types::{
    LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FileRelation, LanguageNaming, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;
use crate::walk::concepts::walk_provider::interface::WalkServicePort as _;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{
    Expansions, OptionalCapability, Provenance, Relation, RelationPromise,
};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::LanguageName;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_relations::{CatalogService, DescriptionService};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::trees::interface::TreesServicePort;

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

/// One checked walk and its matching project, waiting to be linked.
#[derive(Debug)]
pub struct RegistrationService<W, I, D, P, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
{
    /// Name supplied by the provider.
    pub(super) name: LanguageName,
    /// Version of the provider that built the walk.
    pub(super) build: LanguageBuild,
    /// Validated vocabulary and worker dependencies.
    pub(super) walk: NumberedWalk<W, I, D, S, Trees, E>,
    /// Project engine from the same provider.
    pub(super) project: P,
}

impl<I: Instruments, S, Trees: TreesServicePort> LanguageRegistration<I>
    for OrdinaryRegistration<S, Trees>
where
    S: TokenWordsServicePort + Clone + Send + Sync + 'static,
{
    type Trees = Trees;
    fn trees(&self) -> &Trees {
        &self.1
    }
    type Table = S;

    fn symbol_table(&self) -> S {
        self.0.clone()
    }

    type Pending<'a, W, P, D, E>
        = RegistrationService<W, I, D, P, S, Trees, E>
    where
        Self: 'a,
        W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: InternServicePort<Instruments = I>,
        E: CellsServicePort + Send + Sync + 'static,
        P: ProjectEngine + 'static;
}

impl<W, I, D, P, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E> RegistrationServicePort
    for RegistrationService<W, I, D, P, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
    P: ProjectEngine + 'static,
{
    type Registered = LanguageConnection<NumberedWalk<W, I, D, S, Trees, E>, P>;

    fn register(self) -> Self::Registered {
        let instruments = self.walk.instruments.clone();
        crate::connection::concepts::language_connection::factory::new(
            self.walk,
            self.project,
            instruments,
        )
        .connect(self.name, self.build)
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E>
    NumberedWalk<W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    /// Bind the registrar's symbol policy to an already checked walk.
    #[must_use = "the numbered walk owns the checked registration worker"]
    pub(super) fn new(
        workers: W,
        walk: W::Worker,
        dictionaries: D,
        table: S,
        instruments: I,
        checked: CheckedVocabulary,
        trees: Trees,
        cells: E,
    ) -> Self {
        Self {
            workers,
            table,
            walk,
            dictionaries,
            trees,
            cells,
            vocabulary: checked.vocabulary,
            base: checked.base,
            instruments,
        }
    }

    /// Construct a reader's language worker against the registered grammar.
    ///
    /// # Errors
    ///
    /// A factory that changes the grammar or parser configuration after
    /// registration cannot safely reuse the frozen dictionary or cached facts.
    pub fn try_worker(&self) -> Result<W::Worker, WalkError> {
        let worker = self.workers.worker();
        if worker.configuration_identity() != self.walk.configuration_identity()
            || worker.vocabulary() != self.vocabulary
        {
            return Err(WalkError::WorkerMismatch);
        }
        Ok(worker)
    }

    /// Opens one per-worker typed reader retaining the concrete `Fillers::File` consumer path.
    #[must_use = "discarding the typed reader drops the opened worker state"]
    pub fn open_typed(&self) -> TypedWalkReader<'_, W, I, D, S, Trees, E> {
        let instruments = &self.instruments;
        let open_start = instruments.enter(PointName::from(LanguagePoint::Open));
        let layer_start = instruments.enter(PointName::from(LanguagePoint::OpenLayer));
        let fact_words = self.dictionaries.layer(&self.base);
        let named_words = self.dictionaries.layer(&self.base);
        instruments.leave(layer_start, &[]);
        let reader = TypedWalkReader {
            walk: self,
            tree: self.trees.empty(),
            worker: self.try_worker(),
            scratch: <W::Worker as WalkProviderServicePort>::Scratch::default(),
            tokens: &self.table,
            words: Vec::new(),
            fact_words,
            named_words,
            notes: Bytes::default(),
        };
        instruments.leave(open_start, &[]);
        reader
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E> WalkEngine
    for NumberedWalk<W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    fn capabilities(&self) -> Vec<OptionalCapability> {
        let mut promised: Vec<OptionalCapability> = CatalogService
            .all()
            .iter()
            .copied()
            .filter(|&relation| DescriptionService.provenance_of(relation) == Provenance::Trees)
            .filter(|&relation| {
                self.walk.coverage(relation) != Coverage::Absent(AbsenceCause::NotYetRead)
            })
            .filter_map(|relation| match DescriptionService.promise_of(relation) {
                RelationPromise::Baseline => None,
                RelationPromise::Optional(capability) => Some(capability),
            })
            .collect();
        promised.extend_from_slice(self.walk.capabilities());
        promised
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.walk.configuration_identity()
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        self.walk.coverage(relation)
    }
    fn includes_expansions(&self, relation: Relation) -> Expansions {
        self.walk.includes_expansions(relation)
    }
    fn kind_count(&self) -> Count {
        W::Worker::KIND_COUNT
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        self.walk.named_declarations()
    }
    type Reader<'a>
        = TypedWalkReader<'a, W, I, D, S, Trees, E>
    where
        Self: 'a;
    fn open(&self) -> Self::Reader<'_> {
        self.open_typed()
    }
    fn projections(&self) -> &'static [Relation] {
        PROJECTIONS
    }
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.walk.recognizes(path)
    }
    fn render_support(&self) -> RenderSupport {
        match <W::Worker as Fillers>::Renderer::RENDER {
            Some(_) => RenderSupport::Supported,
            None => RenderSupport::Unsupported,
        }
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        self.walk.skips()
    }
    fn source_words(&self) -> SourceWords {
        self.walk.source_words()
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.walk.spells(kind)
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        self.walk.unknown_reasons()
    }
    fn uses_project(&self) -> ProjectUse {
        self.walk.uses_project()
    }
    fn vocabulary(&self) -> WalkVocabulary {
        self.walk.vocabulary()
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E> TypedReader
    for TypedWalkReader<'_, W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    fn release_tree(&mut self){ self.tree.clear(); }
    type Session<'a, C>
        = VisitSession<'a, Self, C, true>
    where
        Self: 'a,
        C: NumberedConsumer + 'a;
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E, C, const CLEAR: bool>
    VisitServicePort for VisitSession<'_, TypedWalkReader<'_, W, I, D, S, Trees, E>, C, CLEAR>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
    C: NumberedConsumer,
{
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        let result = self.walk_file(visit, symbols);
        if CLEAR {
            self.reader.tree.clear();
        }
        result
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E, C, const CLEAR: bool>
    VisitSession<'_, TypedWalkReader<'_, W, I, D, S, Trees, E>, C, CLEAR>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
    C: NumberedConsumer,
{
    /// Reuse the same worker, buffers and receiver for all files.
    fn walk_file(
        &mut self,
        visit: VisitRequest<'_>,
        symbols: &mut Symbols,
    ) -> Result<(), WalkError> {
        let reader = &mut *self.reader;
        let consume = &mut *self.consumer;
        let VisitRequest {
            request,
            naming,
            notes,
            words,
        } = visit;
        let instruments = &reader.walk.instruments;
        let walk_point = PointName::from(LanguagePoint::Walk);
        let walk_start = instruments.enter(walk_point);

        let walk = match &reader.worker {
            Ok(worker) => worker,
            Err(error) => {
                instruments.outcome(
                    walk_point,
                    OutcomeName::from(LanguageOutcome::WorkerMismatch),
                );
                instruments.leave(walk_start, &[]);
                return Err(*error);
            }
        };
        // Registration owns routing. Use the same classifier that selected this language.
        if naming == LanguageNaming::Detected
            && reader.walk.recognizes(request.path) != Recognition::Reads
        {
            instruments.outcome(walk_point, OutcomeName::from(LanguageOutcome::Unsupported));
            instruments.leave(walk_start, &[]);
            return Err(WalkError::Unsupported);
        }

        let clear_start = instruments.enter(PointName::from(LanguagePoint::WalkClear));
        reader.walk.dictionaries.clear(&mut reader.fact_words);
        reader.walk.dictionaries.clear(&mut reader.named_words);
        instruments.leave(clear_start, &[]);

        let writer_start = instruments.enter(PointName::from(LanguagePoint::WalkWriter));
        let writer = reader.tree.writer(W::Worker::KIND_COUNT);
        instruments.leave(writer_start, &[]);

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
                visits: Count::from(0_usize),
            };
            let outcome = {
                let mut lend = crate::connection::concepts::file_visit::factory::new(
                    crate::connection::concepts::facts::factory::new(
                        &reader.walk.walk,
                        &reader.walk.cells,
                        instruments,
                    ),
                    &reader.walk.vocabulary.fields,
                    &mut state,
                    consume,
                    reader.walk.trees.lookup(),
                    reader.tokens,
                    instruments,
                );
                <W::Worker as WalkProviderServicePort>::UseCase::from((walk, writer, &mut reader.scratch, &mut lend))
                    .walk(request)
            };
            (outcome, state.elements, state.visits)
        };

        reader.scratch.reset_after_file();
        shrink_reader_buffers(&mut reader.words, &mut reader.notes);
        reader.walk.dictionaries.clear(&mut reader.fact_words);
        reader.walk.dictionaries.clear(&mut reader.named_words);

        let checked = match outcome {
            Ok(()) if usize::from(visits) != 1_usize => Err(WalkError::Unsupported),
            other => other,
        };
        match checked {
            Ok(()) => {
                instruments.outcome(walk_point, OutcomeName::from(LanguageOutcome::Walked));
                instruments.leave(
                    walk_start,
                    &count_metric(CountName::from(LanguageCount::Elements), elements),
                );
                Ok(())
            }
            Err(error) => {
                let verdict = match error {
                    WalkError::WorkerMismatch => OutcomeName::from(LanguageOutcome::WorkerMismatch),
                    WalkError::Library => OutcomeName::from(LanguageOutcome::Library),
                    WalkError::Unsupported => OutcomeName::from(LanguageOutcome::Unsupported),
                };
                instruments.outcome(walk_point, verdict);
                instruments.leave(walk_start, &[]);
                Err(error)
            }
        }
    }
}

impl<W, I, D, S: TokenWordsServicePort + Send + Sync + 'static, Trees, E> NumberedReader
    for TypedWalkReader<'_, W, I, D, S, Trees, E>
where
    E: CellsServicePort + Send + Sync + 'static,
    Trees: TreesServicePort,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    fn release_tree(&mut self) {
        self.tree = self.walk.trees.empty();
    }

    type Session<'a, C>
        = VisitSession<'a, Self, C, false>
    where
        Self: 'a,
        C: NumberedConsumer + 'a;
}

/// Clears per-visit reader buffers and shrinks oversized allocations back to soft caps.
fn shrink_reader_buffers(words: &mut Vec<Symbol>, notes: &mut Bytes) {
    words.clear();
    if words.capacity() > TRIGGER_WORDS {
        words.shrink_to(RETAIN_WORDS);
    }
    let notes_vec = notes.as_mut();
    notes_vec.clear();
    if notes_vec.capacity() > TRIGGER_NOTES_BYTES {
        notes_vec.shrink_to(RETAIN_NOTES_BYTES);
    }
}
